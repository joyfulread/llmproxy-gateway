use std::io;

use axum::{
    body::Body,
    extract::State,
    response::{IntoResponse, Response},
};
use axum_extra::{
    headers::{authorization::Bearer, Authorization},
    TypedHeader,
};
use futures::TryStreamExt as _;
use hyper::{body::Incoming, StatusCode};
use openai_apikey_manager::OpenAiCredential;
use tokio::task::JoinHandle;
use tokio_util::compat::FuturesAsyncReadCompatExt;

use crate::{
    error_responses::*,
    lifecycle::{Finalizable as _, TxInfoWithDataUsage},
    openai::{error::OpenAIError, handle_openai_response_header, process_response_body},
    parser::{
        io::{new_body, RequestWriter},
        parse_chat_completion, DataUsage, RequestInfo, ShouldSend,
    },
    tokenizer::{get_token_counter, TokenCount, TokenCountInfo},
    upstream::ModelBlackWhiteList,
    AppState,
};

pub async fn handle_chat_completion(
    State(app): State<AppState>,
    TypedHeader(auth): TypedHeader<Authorization<Bearer>>,
    body: Body,
) -> Response {
    let bearer = auth.token();
    let init_state = match app.init_tx(bearer).await {
        Ok(rsp) => rsp,
        Err(rsp) => {
            if rsp.status() == StatusCode::UNAUTHORIZED {
                return (StatusCode::UNAUTHORIZED, INVALID_API_KEY_ERR.to_string()).into_response();
            }
            return rsp;
        }
    };
    let openai_cred = init_state.cred;

    let (parse_result, data_usage) = app
        .proxy_request(body, &openai_cred, init_state.model_black_white_list)
        .await;
    let data_pricing = app.pricing_policy.data_pricing_per_byte();

    let state_with_data_usage = TxInfoWithDataUsage {
        tx_info: init_state.tx_info,
        api_key_info: init_state.api_key_info,
        data_usage,
        data_pricing,
    };

    let (openai_response, should_send, info) = match parse_result {
        Ok(next_step) => next_step,
        Err(response) => {
            state_with_data_usage.finalize(&app);
            return response;
        }
    };

    let token_count = match count_token(&info.model, &info.token_count_info).await {
        Ok(count) => count,
        Err(response) => {
            state_with_data_usage.finalize(&app);
            return response;
        }
    };

    let Some(model_pricing) = app.pricing_policy.get_model_pricing(&info.model) else {
        state_with_data_usage.finalize(&app);
        log::error!("model pricing not found for {}", info.model);
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let state_with_token_estimate =
        state_with_data_usage.with_estimate(info.model, model_pricing, token_count);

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

    let _ = should_send.confirm(info.is_stream).await;

    let Ok(response) = openai_response.await else {
        // join handle error, should not happen
        state_with_rate_limit.only_data_usage().finalize(&app);
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let incoming = match handle_openai_response_header(&app, openai_cred, response).await {
        Ok(incoming) => incoming,
        Err(err_rsp) => {
            state_with_rate_limit.only_data_usage().finalize(&app);
            return err_rsp;
        }
    };

    process_response_body(&app, incoming, info.is_stream, state_with_rate_limit).await
}

impl AppState {
    async fn proxy_request(
        &self,
        body: Body,
        cred: &OpenAiCredential,
        model_black_white_list: Option<ModelBlackWhiteList>,
    ) -> (
        Result<
            (
                JoinHandle<Result<Response<Incoming>, OpenAIError>>,
                ShouldSend<RequestWriter>,
                RequestInfo,
            ),
            Response,
        >,
        DataUsage,
    ) {
        const RING_BUF_SIZE: usize = 4096;

        // json-parser -> write -> async-ring-buffer -> buffer -> bytes chunks -> openai
        let (outbound_writer, request_body) = new_body(RING_BUF_SIZE);

        // send request to openai, for this to happen concurrently, must spawn
        let openai_client = self.openai_provider.clone();
        let cred = cred.clone();
        let openai_response =
            tokio::spawn(async move { openai_client.chat_completion(request_body, &cred).await });

        // user request -> bytes chunk -> async-read -> bufreader -> json-parser
        let inbound_reader = body
            .into_data_stream()
            .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("{e}")))
            .into_async_read()
            .compat();

        // read from user response, parse json, and write to openai
        let (parse_result, data_usage) =
            parse_chat_completion(inbound_reader, outbound_writer, model_black_white_list).await;

        // error transformation.
        let result = match parse_result {
            Ok((info, should_send)) => Ok((openai_response, should_send, info)),
            Err(e) => match e.kind() {
                io::ErrorKind::InvalidInput => {
                    let error_kind = e.kind();
                    if let Some(source) = e.into_inner() {
                        Err((
                            StatusCode::BAD_REQUEST,
                            invalid_json_error(&source.to_string()),
                        )
                            .into_response())
                    } else {
                        log::warn!("error while processing input json: {error_kind}");
                        Err(StatusCode::INTERNAL_SERVER_ERROR.into_response())
                    }
                }
                _ => {
                    log::warn!("error while processing input json: {e}");
                    Err(StatusCode::INTERNAL_SERVER_ERROR.into_response())
                }
            },
        };

        (result, data_usage)
    }
}

async fn count_token(
    model: &str,
    token_count_info: &[TokenCountInfo],
) -> Result<TokenCount, Response> {
    let Ok(token_counter) = get_token_counter(model) else {
        return Err((StatusCode::NOT_FOUND, INVALID_MODEL_NAME.as_str()).into_response());
    };

    // This runs in blocking threadpool.
    token_counter
        .count_token(token_count_info)
        .await
        .map_err(|e| (StatusCode::BAD_REQUEST, model_unsupported(e)).into_response())
}
