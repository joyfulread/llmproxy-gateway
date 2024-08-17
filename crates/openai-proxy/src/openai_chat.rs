use crate::OpenaiClient;
use axum::response::{sse::Event, IntoResponse, Response};
use hyper::{body::Bytes, StatusCode};
use openai::{
    chat::{
        ChatCompletionResponseStream, CreateChatCompletionRequest, CreateChatCompletionResponse,
    },
    error::OpenAIError,
    types::{ChatCompletionStreamOptions, CompletionUsage},
};
use tokio::sync::oneshot;

pub struct ChatCompletionResult {
    /// Err(()) is sent if api result is error, otherwise Ok(Usage).
    /// It should be considered an error if nothing is received and sender
    /// is dropped.
    usage_cb: Option<oneshot::Sender<Result<CompletionUsage, ()>>>,
    result: Result<ChatCompletionResponse, OpenAIError>,
}

pub enum ChatCompletionResponse {
    Stream(ChatCompletionResponseStream),
    NonStream((CreateChatCompletionResponse, Bytes)),
}

impl IntoResponse for ChatCompletionResult {
    fn into_response(self) -> Response {
        let mut usage_cb = self.usage_cb;
        match self.result {
            Ok(rsp) => match rsp {
                ChatCompletionResponse::Stream(stream) => {
                    use tokio_stream::StreamExt as _;
                    axum::response::Sse::new(stream.filter_map(move |result| match result {
                        Ok((rsp, ev)) => {
                            if let Some(rsp) = rsp {
                                if let Some(usage) = rsp.usage {
                                    usage_cb.take().map(|s| s.send(Ok(usage)));
                                    return None;
                                }
                            }
                            let mut event =
                                Event::default().event(ev.event).id(ev.id).data(ev.data);
                            if let Some(retry) = ev.retry {
                                event = event.retry(retry);
                            }
                            Some(Ok(event))
                        }
                        Err(e) => Some(Err(e)),
                    }))
                    .into_response()
                }
                ChatCompletionResponse::NonStream((rsp, bytes)) => {
                    if let Some(usage) = rsp.usage {
                        usage_cb.take().map(|s| s.send(Ok(usage)));
                    }
                    (StatusCode::OK, bytes).into_response()
                }
            },
            Err(e) => {
                usage_cb.take().map(|s| s.send(Err(())));
                match e {
                    OpenAIError::ApiError {
                        code,
                        response,
                        error,
                    } => {
                        log::error!("openai error {}", error);
                        (code, response).into_response()
                    }
                    e => {
                        log::error!("internal error {}", e);
                        StatusCode::INTERNAL_SERVER_ERROR.into_response()
                    }
                }
            }
        }
    }
}

pub async fn chat_complete(
    client: &OpenaiClient,
    mut request: CreateChatCompletionRequest,
) -> (
    ChatCompletionResult,
    oneshot::Receiver<Result<CompletionUsage, ()>>,
) {
    let result = if request.stream.is_some_and(|stream| stream) {
        // include usage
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
