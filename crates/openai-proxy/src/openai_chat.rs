use crate::OpenaiClient;
use axum::response::{sse::Event, IntoResponse, Response, Sse};
use hyper::{body::Bytes, StatusCode};
use openai::{
    chat::{
        ChatCompletionResponseStream, CreateChatCompletionRequest, CreateChatCompletionResponse,
    },
    error::OpenAIError,
    types::*,
};
use tokio::sync::{mpsc::unbounded_channel, oneshot};
use tokio_stream::{wrappers::UnboundedReceiverStream, StreamExt};

pub struct ChatCompletionResult {
    /// Err(bool) is sent if api result is error, otherwise Ok(Usage).
    /// The bool value indicates whether frozen credit should be force
    /// deducted.
    /// It should be considered an error if nothing is received and sender
    /// is dropped.
    usage_cb: Option<oneshot::Sender<Result<CompletionUsage, ()>>>,
    result: Result<ChatCompletionResponse, OpenAIError>,
}

/// Two types of responses.
pub enum ChatCompletionResponse {
    Stream(ChatCompletionResponseStream),
    NonStream((CreateChatCompletionResponse, Bytes)),
}

pub async fn chat_complete(
    client: &OpenaiClient,
    mut request: CreateChatCompletionRequest,
) -> (
    ChatCompletionResult,
    oneshot::Receiver<Result<CompletionUsage, ()>>,
) {
    let result = if request.stream.is_some_and(|stream| stream) {
        // always add `include_usage`
        request.stream_options = Some(ChatCompletionStreamOptions {
            include_usage: true,
        });
        openai::chat::Chat::new(client)
            .create_stream(request)
            .await
            .map(ChatCompletionResponse::Stream)
    } else {
        openai::chat::Chat::new(client)
            .create(request)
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
                        log::error!("openai error {}", error);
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
