use std::{io, sync::Arc};

use axum::{
    body::Body,
    extract::State,
    response::{IntoResponse, Response},
};
use axum_extra::{
    headers::{authorization::Bearer, Authorization},
    TypedHeader,
};
use bytes::Bytes;
use futures::{stream::IntoAsyncRead, TryStreamExt as _};
use hyper::{body::Incoming, StatusCode};
use openai::{chat::Chat, error::OpenAIError};
use tokio::{sync::mpsc::channel, task::JoinHandle};
use tokio_stream::{wrappers::ReceiverStream, StreamExt};
use tokio_util::compat::{Compat, FuturesAsyncReadCompatExt};

use crate::{
    error_responses::*,
    openai_chat::get_chat_complete_response,
    parser::{
        chat_completion::ChatCompletionContext,
        io::{new_body, RequestWriter},
        parse_chat_completion,
    },
    tokenizer::get_token_counter,
    AppState, OpenaiClient,
};

pub type FreezeId = u64;

pub enum CheckQuota {
    Ok(FreezeId),
    InvalidApiKey,
    RateLimit,
    InsufficentBalance,
    InternalError,
}

// TODO: optimize the memory usage and copying of the whole pipeline.

pub async fn handle_chat_completion(
    State(app): State<AppState>,
    TypedHeader(auth): TypedHeader<Authorization<Bearer>>,
    body: Body,
) -> Response {
    // Check whether the API is active.
    let bearer = auth.token();
    if !app.check_api_key(bearer).await {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    log::debug!("received new chat completion request");

    // Bridging:
    // body -- (inbound reader) -> parser -- (outbound_writer) -> openai_response
    let openai_client = app.openai_client.clone();
    let (inbound_reader, outbound_writer, openai_response) = bridge_request(body, openai_client);

    // This thread is responsible for parsing inbounding json.
    let (context, should_send) = match parse_chat_completion(inbound_reader, outbound_writer).await
    {
        Ok(result) => result,
        Err(e) => match e.kind() {
            io::ErrorKind::InvalidInput => {
                let error_kind = e.kind();
                if let Some(source) = e.into_inner() {
                    let rsp = (
                        StatusCode::BAD_REQUEST,
                        invalid_json_error(&source.to_string()),
                    );
                    return rsp.into_response();
                } else {
                    log::warn!("error while processing input json: {error_kind}");
                    return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                }
            }
            _ => {
                log::warn!("error while processing input json: {e}");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        },
    };
    let stream = matches!(context.stream, Some(true));
    log::debug!("finished request parsing");

    // Ask upstream service whether the user has enough credit.
    let validated = match validate_premission(&app, bearer, context).await {
        Ok(permissions) => permissions,
        Err(rsp) => return rsp,
    };

    // TODO: test that no request is completed if `confirm` is not called.
    // Even if here we encounter error, we should continue to finish usage account.
    let _ = should_send.confirm(stream).await;

    log::debug!("awaiting reponse");
    let Ok(response) = openai_response.await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let (result, usage) = get_chat_complete_response(response, stream).await;

    app.unfreeze_and_deduct(
        validated.model,
        validated.freeze_id,
        validated.data_usage,
        usage,
        validated.prompt_token_estimate,
    )
    .await;
    result.into_response()
}

type InboundReader = Compat<IntoAsyncRead<ReceiverStream<Result<Bytes, io::Error>>>>;

fn bridge_request(
    body: Body,
    openai_client: Arc<OpenaiClient>,
) -> (
    InboundReader,
    RequestWriter,
    JoinHandle<Result<Response<Incoming>, OpenAIError>>,
) {
    const RING_BUF_SIZE: usize = 64 * 1024;
    const DEFAULT_CHANNEL_SIZE: usize = 8;
    let (outbound_writer, request_body) = new_body(RING_BUF_SIZE);
    let (tx, rx) = channel(DEFAULT_CHANNEL_SIZE);

    // spawn a task to send request to openai.
    let openai_response =
        tokio::spawn(async move { Chat::new(&openai_client).create_raw(request_body).await });

    // task that attempt to send body bytes to json parser.
    tokio::spawn(async move {
        let mut data_stream = body.into_data_stream();
        while let Some(bytes) = data_stream.next().await {
            let bytes = bytes.map_err(|e| io::Error::new(io::ErrorKind::Other, format!("{e}")));
            if tx.send(bytes).await.is_err() {
                break;
            }
        }
    });
    let inbound_reader = tokio_stream::wrappers::ReceiverStream::new(rx)
        .into_async_read()
        .compat();

    (inbound_reader, outbound_writer, openai_response)
}

struct ValidatedInfo {
    freeze_id: u64,
    model: String,
    prompt_token_estimate: i32,
    data_usage: usize,
}

async fn validate_premission(
    app: &AppState,
    bearer: &str,
    context: ChatCompletionContext,
) -> Result<ValidatedInfo, Response> {
    // validate parsed context and check balance
    let Some(model) = context.model else {
        let rsp = (
            StatusCode::BAD_REQUEST,
            invalid_json_error("`model` not provided"),
        );
        return Err(rsp.into_response());
    };

    let Ok(token_counter) = get_token_counter(&model) else {
        return Err((StatusCode::NOT_FOUND, INVALID_MODEL_NAME.as_str()).into_response());
    };

    // This runs in blocking threadpool.
    let prompt_token_estimate = match token_counter.count_token(&context.token_count_info).await {
        Ok(count) => count,
        Err(cause) => {
            let rsp = (StatusCode::BAD_REQUEST, model_unsupported(cause));
            return Err(rsp.into_response());
        }
    };

    let data_usage = context.parsed_bytes;
    let freeze_id = match app
        .check_and_freeze_quota(&model, bearer, prompt_token_estimate, data_usage)
        .await
    {
        CheckQuota::Ok(chat_id) => chat_id,
        CheckQuota::InvalidApiKey => {
            let rsp = (StatusCode::UNAUTHORIZED, INVALID_API_KEY_ERR.as_str());
            return Err(rsp.into_response());
        }
        CheckQuota::RateLimit => {
            let rsp = (StatusCode::TOO_MANY_REQUESTS, RATE_LIMIT_ERR.as_str());
            return Err(rsp.into_response());
        }
        CheckQuota::InsufficentBalance => {
            let rsp = (StatusCode::TOO_MANY_REQUESTS, INSUFFICIENT_QUOTA.as_str());
            return Err(rsp.into_response());
        }
        CheckQuota::InternalError => {
            return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
        }
    };
    log::info!("new chat request FreezeId={}", freeze_id);
    Ok(ValidatedInfo {
        freeze_id,
        model,
        prompt_token_estimate,
        data_usage,
    })
}
