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
use tokio::task::JoinHandle;
use tokio_util::compat::FuturesAsyncReadCompatExt;

use crate::{
    error_responses::*,
    openai::{error::OpenAIError, handle_openai_response_header, process_response_body},
    parser::{
        io::{new_body, RequestWriter},
        parse_chat_completion, DataUsage, RequestInfo, ShouldSend,
    },
    tokenizer::{get_token_counter, TokenCountInfo},
    upstreams::{InitApiTxResponse, OpenAiCredential},
    AppState,
};

pub async fn handle_chat_completion(
    State(app): State<AppState>,
    TypedHeader(auth): TypedHeader<Authorization<Bearer>>,
    body: Body,
) -> Response {
    let bearer = auth.token();
    let InitApiTxResponse { txid, cred } = match app.init_tx(bearer).await {
        Ok(rsp) => rsp,
        Err(rsp) => return rsp,
    };

    let (parse_result, data_usage) = app.proxy_request(body, cred).await;
    if let Err(rsp) = app.on_data_usage(txid, data_usage).await {
        return rsp;
    }

    let (openai_response, should_send, info) = match parse_result {
        Ok(next_step) => next_step,
        Err(response) => return response,
    };

    let input_token_estimate = match count_token(&info.model, &info.token_count_info).await {
        Ok(count) => count as u32,
        Err(response) => return response,
    };
    if let Err(rsp) = app
        .on_input_token_estimate(txid, input_token_estimate)
        .await
    {
        return rsp;
    };

    let _ = should_send.confirm(info.is_stream).await;

    let Ok(response) = openai_response.await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let incoming = match handle_openai_response_header(response).await {
        Ok(incoming) => incoming,
        Err(err_rsp) => {
            // On error, do not deduct user credit.
            app.on_completion_usage(txid, None).await;
            return err_rsp;
        }
    };

    process_response_body(&app, incoming, info.is_stream, txid).await
}

impl AppState {
    async fn proxy_request(
        &self,
        body: Body,
        cred: OpenAiCredential,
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
        let openai_response = tokio::spawn(async move {
            openai_client
                .chat_completion(
                    request_body,
                    &cred.api_key,
                    cred.org_id.as_deref(),
                    cred.project_id.as_deref(),
                )
                .await
        });

        // user request -> bytes chunk -> async-read -> bufreader -> json-parser
        let inbound_reader = body
            .into_data_stream()
            .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("{e}")))
            .into_async_read()
            .compat();

        // read from user response, parse json, and write to openai
        let (parse_result, data_usage) =
            parse_chat_completion(inbound_reader, outbound_writer).await;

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

async fn count_token(model: &str, token_count_info: &[TokenCountInfo]) -> Result<i32, Response> {
    let Ok(token_counter) = get_token_counter(model) else {
        return Err((StatusCode::NOT_FOUND, INVALID_MODEL_NAME.as_str()).into_response());
    };

    // This runs in blocking threadpool.
    token_counter
        .count_token(token_count_info)
        .await
        .map_err(|e| (StatusCode::BAD_REQUEST, model_unsupported(e)).into_response())
}
