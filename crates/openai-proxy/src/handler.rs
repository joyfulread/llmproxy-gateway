use std::{io, sync::LazyLock, task::Poll};

use actson::{feeder::JsonFeeder as _, tokio::AsyncBufReaderJsonFeeder, JsonEvent, JsonParser};
use async_ringbuf::AsyncHeapProd;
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
use json_stream_writer::AsyncJsonStreamWriter;
use openai::{chat::Chat, error::ApiError};
use tokio::io::BufReader;
use tokio_util::compat::{Compat, FuturesAsyncReadCompatExt};

use crate::{
    openai_chat::get_chat_complete_response,
    parser::{
        chat_completion::{ChatCompletionContext, ChatCompletionState},
        io::{json_parse_error, new_body, RequestWriter},
        ParseEvent, PushEventNotify as _,
    },
    AppState,
};

const INSUFFICIENT_BALANCE_MSG: &str =
    "You exceeded your current quota, please check your plan and billing details.";
const INVALID_API_MSG: &str = "Incorrect API key provided";
const RATE_LIMIT_MSG: &str = "Rate limit reached for requests";
static INVALID_MODEL_NAME: LazyLock<String> = LazyLock::new(|| {
    serde_json::to_string(&ApiError {
        message: "The model does not exist or you do not have access to it.".to_string(),
        r#type: Some("invalid_request_error".to_string()),
        param: None,
        code: Some("model_not_found".to_string()),
    })
    .unwrap()
});
static INSUFFICIENT_QUOTA: LazyLock<String> = LazyLock::new(|| {
    serde_json::to_string(&ApiError {
        message: INSUFFICIENT_BALANCE_MSG.to_string(),
        r#type: Some("insufficient_quota".to_string()),
        param: None,
        code: Some("insufficient_quota".to_string()),
    })
    .unwrap()
});
static INVALID_API_KEY_ERR: LazyLock<String> = LazyLock::new(|| {
    serde_json::to_string(&ApiError {
        message: INVALID_API_MSG.to_string(),
        r#type: Some("invalid_request_error".to_string()),
        param: None,
        code: Some("invalid_api_key".to_string()),
    })
    .unwrap()
});
static RATE_LIMIT_ERR: LazyLock<String> = LazyLock::new(|| {
    serde_json::to_string(&ApiError {
        message: RATE_LIMIT_MSG.to_string(),
        r#type: Some("rate_limit_error".to_string()),
        param: None,
        code: Some("rate_limit_exceeded".to_string()),
    })
    .unwrap()
});

pub type FreezeId = u64;

pub enum CheckQuota {
    Ok(FreezeId),
    InvalidApiKey,
    RateLimit,
    InsufficentBalance,
    InternalError,
}

pub struct ShouldSend {
    output_writer: AsyncJsonStreamWriter<Compat<AsyncHeapProd<u8>>>,
}

impl ShouldSend {
    pub async fn confirm(mut self, stream: bool) -> io::Result<()> {
        if stream {
            // write stream options
            self.output_writer.name("").await?;
            self.output_writer.begin_object().await?;
            self.output_writer.name("").await?;
            self.output_writer.bool_value(true).await?;
            self.output_writer.end_object().await?;
            todo!()
        }
        self.output_writer.end_object().await?;
        self.output_writer.finish_document().await;
        Ok(())
    }
}

// TODO: before end_object() and `finish document`
// 1. check required fields.
// 2. compute total credit and data usage.
// 3. credit check.
// 4. add stream options.
// 5. end_object and finish_document
pub async fn parse_chat_completion(
    body: Body,
    request_writer: RequestWriter,
) -> Result<(ChatCompletionContext, ShouldSend), io::Error> {
    let mut json_parser = JsonParser::new(AsyncBufReaderJsonFeeder::new(BufReader::new(
        body.into_data_stream()
            .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("{e}")))
            .into_async_read()
            .compat(),
    )));
    let mut parser_state = ChatCompletionState::Init;
    let mut parser_context = ChatCompletionContext {
        model: None,
        stream: None,
        messages_count: 0,
        parsed_bytes: 0,
        token_count_info: Vec::new(),
    };
    let mut output_writer = AsyncJsonStreamWriter::new(request_writer);

    // parser loop

    while let Some(event) = json_parser.next_event().map_err(json_parse_error)? {
        let push_return = match event {
            JsonEvent::NeedMoreInput => {
                json_parser
                    .feeder
                    .fill_buf()
                    .await
                    .map_err(json_parse_error)?;
                parser_state
                    .push_event(
                        ParseEvent::FillInput,
                        &json_parser,
                        &mut output_writer,
                        &mut parser_context,
                    )
                    .await?
            }
            event => {
                parser_state
                    .push_event(
                        ParseEvent::Json(event),
                        &json_parser,
                        &mut output_writer,
                        &mut parser_context,
                    )
                    .await?
            }
        };
        if matches!(push_return, Poll::Ready(())) {
            if !json_parser.next_event().is_ok_and(|s| s.is_some()) {
                return Err(json_parse_error("invalid json, unfinished events"));
            }
            // need to poll once more for feeder to know it's done.
            // TODO: figure out why.
            let _ = json_parser.feeder.fill_buf().await;
            if !json_parser.feeder.is_done() {
                return Err(json_parse_error("invalid json, trailing data"));
            }
            break;
        }
    }
    parser_context.parsed_bytes = json_parser.parsed_bytes();
    Ok((parser_context, ShouldSend { output_writer }))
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
    let (request_writer, request_body) = new_body(RING_BUF_SIZE);

    // spawn a task to send request.
    let incoming_response =
        tokio::spawn(async move { Chat::new(&app.openai_client).create_raw(request_body).await });

    // meanwhile start to decode incoming response and write request.
    let (context, should_send) = parse_chat_completion(body, request_writer).await.unwrap();
    let stream = context.stream.is_some_and(|o| o);

    // check balance and see if we should let go.
    should_send.confirm(stream).await.unwrap();

    //     let model = request.model.clone();
    //     let Ok(prompt_token_estimate) = count_prompt_token(&model, &request) else {
    //         let rsp = (StatusCode::NOT_FOUND, INVALID_MODEL_NAME.as_str());
    //         return rsp.into_response();
    //     };

    //     let chat_id = match app
    //         .check_and_freeze_quota(&model, bearer, prompt_token_estimate)
    //         .await
    //     {
    //         CheckQuota::Ok(chat_id) => chat_id,
    //         CheckQuota::InvalidApiKey => {
    //             let rsp = (StatusCode::UNAUTHORIZED, INVALID_API_KEY_ERR.as_str());
    //             return rsp.into_response();
    //         }
    //         CheckQuota::RateLimit => {
    //             let rsp = (StatusCode::TOO_MANY_REQUESTS, RATE_LIMIT_ERR.as_str());
    //             return rsp.into_response();
    //         }
    //         CheckQuota::InsufficentBalance => {
    //             let rsp = (StatusCode::TOO_MANY_REQUESTS, INSUFFICIENT_QUOTA.as_str());
    //             return rsp.into_response();
    //         }
    //         CheckQuota::InternalError => {
    //             return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    //         }
    //     };
    //     log::info!("new chat request ChatId={}", chat_id);

    let (result, usage) =
        get_chat_complete_response(incoming_response.await.unwrap(), stream).await;

    // app.unfreeze_and_deduct(model, chat_id, usage, prompt_token_estimate as u32)
    //     .await;
    result.into_response()
}
