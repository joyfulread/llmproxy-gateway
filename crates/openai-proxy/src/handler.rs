use std::{error::Error, io};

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
use hyper::StatusCode;
use openai::chat::Chat;
use tokio::sync::mpsc::channel;
use tokio_stream::StreamExt;
use tokio_util::compat::FuturesAsyncReadCompatExt;

use crate::{
    error_responses::*,
    openai_chat::get_chat_complete_response,
    parser::{
        io::new_body,
        parse_chat_completion,
    },
    tokenizer::get_token_counter,
    AppState,
};

pub type FreezeId = u64;

pub enum CheckQuota {
    Ok(FreezeId),
    InvalidApiKey,
    RateLimit,
    InsufficentBalance,
    InternalError,
}

pub async fn handle_chat_completion(
    State(app): State<AppState>,
    TypedHeader(auth): TypedHeader<Authorization<Bearer>>,
    body: Body,
) -> Response {
    let bearer = auth.token();
    if !app.check_api_key(bearer).await {
        return StatusCode::UNAUTHORIZED.into_response();
    }

    const RING_BUF_SIZE: usize = 16 * 1024;
    const DEFAULT_CHANNEL_SIZE: usize = 4;
    let (request_writer, request_body) = new_body(RING_BUF_SIZE);
    let (tx, rx) = channel(DEFAULT_CHANNEL_SIZE);

    // spawn a task to send request to openai.
    let openai_client = app.openai_client.clone();
    let incoming_response =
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
    let body_reader = tokio_stream::wrappers::ReceiverStream::new(rx)
        .into_async_read()
        .compat();

    // meanwhile start to decode incoming response and write request.
    let (context, should_send) = match parse_chat_completion(body_reader, request_writer).await {
        Ok(result) => result,
        Err(e) => match e.kind() {
            io::ErrorKind::InvalidInput => {
                if let Some(source) = e.source() {
                    let rsp = (
                        StatusCode::BAD_REQUEST,
                        invalid_json_error(&source.to_string()),
                    );
                    return rsp.into_response();
                } else {
                    log::warn!("error while processing input json: {e}");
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

    // validate parsed context and check balance
    let Some(model) = context.model else {
        let rsp = (
            StatusCode::BAD_REQUEST,
            invalid_json_error("`model` not provided"),
        );
        return rsp.into_response();
    };

    let Ok(token_counter) = get_token_counter(&model) else {
        return (StatusCode::NOT_FOUND, INVALID_MODEL_NAME.as_str()).into_response();
    };

    let prompt_token_estimate = match token_counter.count_token(context.token_count_info).await {
        Ok(count) => count,
        Err(cause) => {
            let rsp = (StatusCode::BAD_REQUEST, model_unsupported(cause));
            return rsp.into_response();
        }
    };

    let data_usage = context.parsed_bytes;
    let chat_id = match app
        .check_and_freeze_quota(&model, bearer, prompt_token_estimate, data_usage)
        .await
    {
        CheckQuota::Ok(chat_id) => chat_id,
        CheckQuota::InvalidApiKey => {
            let rsp = (StatusCode::UNAUTHORIZED, INVALID_API_KEY_ERR.as_str());
            return rsp.into_response();
        }
        CheckQuota::RateLimit => {
            let rsp = (StatusCode::TOO_MANY_REQUESTS, RATE_LIMIT_ERR.as_str());
            return rsp.into_response();
        }
        CheckQuota::InsufficentBalance => {
            let rsp = (StatusCode::TOO_MANY_REQUESTS, INSUFFICIENT_QUOTA.as_str());
            return rsp.into_response();
        }
        CheckQuota::InternalError => {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    log::info!("new chat request ChatId={}", chat_id);

    // confirm that now we can.
    // Note that even if here we encounter error, we should continue to finish usage account.
    let _ = should_send.confirm(stream).await;

    let Ok(response) = incoming_response.await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let (result, usage) = get_chat_complete_response(response, stream).await;

    app.unfreeze_and_deduct(model, chat_id, usage, prompt_token_estimate as u32)
        .await;
    result.into_response();
    StatusCode::OK.into_response()
}
