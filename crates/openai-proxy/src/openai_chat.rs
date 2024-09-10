use std::pin::Pin;

use axum::response::{sse::Event, IntoResponse, Response, Sse};
use futures::Stream;
use hyper::{
    body::{Bytes, Incoming},
    StatusCode,
};
use openai::{error::OpenAIError, eventsource_stream, types::*};
use serde::Deserialize;
use tokio::sync::{mpsc::unbounded_channel, oneshot};
use tokio_stream::{wrappers::UnboundedReceiverStream, StreamExt as _};

pub struct ChatCompletionResult {
    /// Err(bool) is sent if api result is error, otherwise Ok(Usage).
    /// The bool value indicates whether frozen credit should be force
    /// deducted.
    /// It should be considered an error if nothing is received and sender
    /// is dropped.
    usage_cb: Option<oneshot::Sender<Result<CompletionUsage, ()>>>,
    result: Result<ChatCompletionResponse, OpenAIError>,
}

pub type ChatCompletionResponseStream = Pin<
    Box<
        dyn Stream<
                Item = Result<
                    (Option<ChatCompletionUsage>, eventsource_stream::Event),
                    OpenAIError,
                >,
            > + Send,
    >,
>;

/// all we need to deserialize from response stream is the `usage` field.
#[derive(Deserialize)]
pub struct ChatCompletionUsage {
    pub usage: Option<CompletionUsage>,
}

/// Two types of responses.
pub enum ChatCompletionResponse {
    Stream(ChatCompletionResponseStream),
    NonStream((ChatCompletionUsage, Bytes)),
}

pub async fn get_chat_complete_response(
    incoming: Result<Response<Incoming>, OpenAIError>,
    stream: bool,
) -> (
    ChatCompletionResult,
    oneshot::Receiver<Result<CompletionUsage, ()>>,
) {
    // TODO: we will be extracting information from header.
    let result = if stream {
        Ok(ChatCompletionResponse::Stream(
            openai::client::stream_from_incoming_response(incoming).await,
        ))
    } else {
        openai::client::deserialize_incoming_response(incoming)
            .await
            .map(ChatCompletionResponse::NonStream)
    };
    let (usage_cb, usage) = oneshot::channel();
    (
        ChatCompletionResult {
            usage_cb: Some(usage_cb),
            result,
        },
        usage,
    )
}

impl IntoResponse for ChatCompletionResult {
    fn into_response(self) -> Response {
        let mut usage_cb = self.usage_cb;
        let rsp = match self.result {
            Err(e) => {
                // send `Err(())` to usage_cb.
                usage_cb.take().map(|s| s.send(Err(())));
                match e {
                    OpenAIError::ApiError {
                        code,
                        response,
                        error,
                    } => {
                        // API returns 429 also when:
                        // "You exceeded your current quota, please check your plan and billing details."
                        if code == StatusCode::TOO_MANY_REQUESTS
                            && error.r#type != Some("insufficient_quota".to_string())
                        {
                            log::error!("Rate limited: {}", error.message);
                        }
                        return (code, response).into_response();
                    }
                    e => {
                        log::error!("internal error {}", e);
                        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                    }
                }
            }
            Ok(rsp) => rsp,
        };
        match rsp {
            ChatCompletionResponse::Stream(stream) => {
                let event_stream = process_response_stream(stream, usage_cb);
                Sse::new(event_stream).into_response()
            }
            ChatCompletionResponse::NonStream((rsp, bytes)) => {
                if let Some(usage) = rsp.usage {
                    usage_cb.take().map(|s| s.send(Ok(usage)));
                }
                (StatusCode::OK, bytes).into_response()
            }
        }
    }
}

// TODO: reduce the two-bridge into one-bridge
fn process_response_stream(
    mut chat_stream: ChatCompletionResponseStream,
    mut usage_cb: Option<oneshot::Sender<Result<CompletionUsage, ()>>>,
) -> UnboundedReceiverStream<Result<Event, OpenAIError>> {
    let (s, r) = unbounded_channel();
    tokio::spawn(async move {
        while let Some(result) = chat_stream.next().await {
            match result {
                Ok((rsp, ev)) => {
                    if let Some(rsp) = rsp {
                        if let Some(usage) = rsp.usage {
                            usage_cb.take().map(|s| s.send(Ok(usage)));
                        }
                    }
                    let event = Event::default().event(ev.event).id(ev.id).data(ev.data);
                    let _ = s.send(Ok(event));
                }
                Err(e) => {
                    let _ = s.send(Err(e));
                }
            }
        }
    });
    UnboundedReceiverStream::new(r)
}
