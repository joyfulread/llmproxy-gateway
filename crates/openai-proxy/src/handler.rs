use std::time::Duration;

use async_openai_types::types::{ChatCompletionStreamOptions, CreateChatCompletionRequest};
use axum::{
    body::Body,
    debug_handler,
    extract::State,
    response::{IntoResponse, Response},
};
use axum_extra::{
    headers::{authorization::Bearer, Authorization},
    TypedHeader,
};
use bytes::Buf;
use futures::StreamExt as _;
use hyper::StatusCode;

use crate::{
    error_responses::*,
    lifecycle::{Finalizable as _, TxInfoWithDataUsage},
    openai::{handle_openai_response_header, process_response_body},
    tokenizer::{get_token_counter, TokenCount},
    upstream::ModelBlackWhiteList,
    utils::BufList,
    AppState, READ_CHUNK_TIMEOUT,
};

pub struct DataUsage(pub usize);

#[debug_handler]
pub async fn handle_chat_completion(
    State(app): State<AppState>,
    TypedHeader(auth): TypedHeader<Authorization<Bearer>>,
    body: Body,
) -> Response {
    let bearer = auth.token();
    // 1. check api key signature, and extract api key info.
    // 2. create pending order with minimal freeze credit.
    // 3. getting pending txid, and user's accumulated topup.
    // 4. get and check concurrency limit.
    let init_state = match app.init_tx(bearer).await {
        Ok(rsp) => rsp,
        Err(rsp) => {
            if rsp.status() == StatusCode::UNAUTHORIZED {
                return (StatusCode::UNAUTHORIZED, INVALID_API_KEY_ERR.to_string()).into_response();
            }
            return rsp;
        }
    };

    // 5. read request body, parse request.
    // 6. check that model fits black/white list requirements.
    let (parse_result, data_usage) =
        parse_request(body, READ_CHUNK_TIMEOUT, init_state.model_black_white_list).await;
    let state_with_data_usage = TxInfoWithDataUsage {
        tx_info: init_state.tx_info,
        api_key_info: init_state.api_key_info,
        data_usage,
        data_pricing: app.pricing_policy.data_pricing_per_byte(),
    };
    let request = match parse_result {
        Ok(request) => request,
        Err(response) => {
            state_with_data_usage.finalize(&app);
            return response;
        }
    };

    // 7. get model pricing based on `model`.
    // 8. estimate prompt tokens and number of images in the request.
    let Some(model_pricing) = app.pricing_policy.get_model_pricing(&request.model) else {
        state_with_data_usage.finalize(&app);
        log::error!("model pricing not found for {}", request.model);
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let (mut request, token_count) = match count_token(request).await {
        Ok(count) => count,
        Err(response) => {
            state_with_data_usage.finalize(&app);
            return response;
        }
    };
    let state_with_token_estimate =
        state_with_data_usage.with_estimate(request.model.clone(), model_pricing, token_count);

    // 9. Get rate limit policy based on model and accumulated topup.
    // 10. Execute rate limit check.
    // 11. Credit freeze based on estimated token count.
    let state_with_rate_limit = match app.check_tx(state_with_token_estimate).await {
        Ok(limit) => limit,
        Err((info, rsp)) => {
            info.only_data_usage().finalize(&app);
            match rsp.status() {
                StatusCode::PAYMENT_REQUIRED => {
                    return (StatusCode::PAYMENT_REQUIRED, INSUFFICIENT_QUOTA.to_string())
                        .into_response()
                }
                _ => {
                    return rsp;
                }
            }
        }
    };

    // 12. obtain openai credential.
    // 13. send request to openai.
    let openai_cred = match app
        .get_openai_api_key(&request.model, &state_with_rate_limit.api_key_info.key)
        .await
    {
        Ok(cred) => cred,
        Err(rsp) => return rsp,
    };
    let is_stream = request.stream.is_some_and(|s| s);
    if is_stream {
        request.stream_options = Some(ChatCompletionStreamOptions {
            include_usage: true,
        });
    }
    let request = {
        let req_str = serde_json::to_string(&request);
        drop(request);
        match req_str {
            Ok(req) => req,
            Err(e) => {
                log::error!("error serializing request: {e}");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        }
    };
    let response = app
        .openai_provider
        .chat_completion(request, &openai_cred)
        .await;

    let incoming = match handle_openai_response_header(
        &app,
        &state_with_rate_limit.model,
        openai_cred,
        response,
    )
    .await
    {
        Ok(incoming) => incoming,
        Err(err_rsp) => {
            state_with_rate_limit.only_data_usage().finalize(&app);
            return err_rsp;
        }
    };

    process_response_body(&app, incoming, is_stream, state_with_rate_limit).await
}

async fn parse_request(
    body: Body,
    chunk_timeout: Duration,
    model_black_white_list: Option<ModelBlackWhiteList>,
) -> (Result<CreateChatCompletionRequest, Response>, DataUsage) {
    let mut data_stream = body.into_data_stream();
    let mut data_usage = 0;
    let mut buf_list = BufList::new();
    loop {
        match tokio::time::timeout(chunk_timeout, data_stream.next()).await {
            Ok(Some(Ok(chunk))) => {
                data_usage += chunk.len();
                buf_list.push(chunk);
            }
            Ok(Some(Err(e))) => {
                log::error!("error reading request body: {}", e);
                return (
                    Err(StatusCode::BAD_REQUEST.into_response()),
                    DataUsage(data_usage),
                );
            }
            Ok(None) => break,
            Err(_) => {
                log::error!("timeout reading request body");
                return (
                    Err(StatusCode::REQUEST_TIMEOUT.into_response()),
                    DataUsage(data_usage),
                );
            }
        }
    }
    let req: CreateChatCompletionRequest = match serde_json::from_reader(buf_list.reader()) {
        Ok(req) => req,
        Err(e) => {
            log::error!("error parsing request body: {}", e);
            return (
                Err((StatusCode::BAD_REQUEST, INVALID_JSON_ERROR.as_str()).into_response()),
                DataUsage(data_usage),
            );
        }
    };
    if let Some(bw_list) = model_black_white_list {
        match bw_list {
            ModelBlackWhiteList::BlackList(l) => {
                if l.contains(&req.model) {
                    return (
                        Err((StatusCode::FORBIDDEN, MODEL_IN_BLACK_LIST.as_str()).into_response()),
                        DataUsage(data_usage),
                    );
                }
            }
            ModelBlackWhiteList::WhiteList(l) => {
                if !l.contains(&req.model) {
                    return (
                        Err((StatusCode::FORBIDDEN, MODEL_NOT_IN_WHITE_LIST.as_str())
                            .into_response()),
                        DataUsage(data_usage),
                    );
                }
            }
        }
    }
    (Ok(req), DataUsage(data_usage))
}

async fn count_token(
    request: CreateChatCompletionRequest,
) -> Result<(CreateChatCompletionRequest, TokenCount), Response> {
    let Ok(token_counter) = get_token_counter(&request.model) else {
        return Err((StatusCode::NOT_FOUND, INVALID_MODEL_NAME.as_str()).into_response());
    };

    // This runs in blocking threadpool.
    token_counter
        .count_token(request)
        .await
        .map_err(|e| (StatusCode::BAD_REQUEST, model_unsupported(e)).into_response())
}
