use crate::OpenaiClient;
use axum::response::{sse::Event, IntoResponse, Response, Sse};
use hyper::{body::Bytes, StatusCode};
use openai::{
    chat::{
        ChatCompletionResponseStream, CreateChatCompletionRequest, CreateChatCompletionResponse,
    },
    error::OpenAIError,
    types::{ChatCompletionRequestMessage, ChatCompletionStreamOptions, CompletionUsage},
};
use tiktoken_rs::CoreBPE;
use tokio::sync::oneshot;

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
    log::info!("upon chat_completion request");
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
                use tokio_stream::StreamExt as _;
                let event_stream = stream.map(move |r| match r {
                    Ok((rsp, ev)) => {
                        if let Some(rsp) = rsp {
                            if let Some(usage) = rsp.usage {
                                usage_cb.take().map(|s| s.send(Ok(usage)));
                            }
                        }
                        let event = Event::default().event(ev.event).id(ev.id).data(ev.data);
                        Ok(event)
                    }
                    Err(e) => Err(e),
                });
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

// token count utilities.

pub fn count_prompt(model: &str, tokenizer: CoreBPE, request: &CreateChatCompletionRequest) -> i32 {
    let (tokens_per_message, tokens_per_name) = if model.starts_with("gpt-3.5") {
        (
            4,  // every message follows <im_start>{role/name}\n{content}<im_end>\n
            -1, // if there's a name, the role is omitted
        )
    } else {
        (3, 1)
    };
    request
        .messages
        .iter()
        .map(|msg| count_token(tokens_per_message, tokens_per_name, &tokenizer, msg))
        .sum::<i32>()
}

fn count_token(
    tokens_per_message: i32,
    tokens_per_name: i32,
    tokenizer: &CoreBPE,
    msg: &ChatCompletionRequestMessage,
) -> i32 {
    let mut num_tokens = 0i32;
    match msg {
        openai::types::ChatCompletionRequestMessage::System(msg) => {
            num_tokens += tokenizer.encode_with_special_tokens("system").len() as i32;
            num_tokens += tokenizer.encode_with_special_tokens(&msg.content).len() as i32;
            if let Some(name) = &msg.name {
                num_tokens += tokenizer.encode_with_special_tokens(name).len() as i32;
                num_tokens += tokens_per_name;
            }
        }
        openai::types::ChatCompletionRequestMessage::User(msg) => {
            num_tokens += tokenizer.encode_with_special_tokens("user").len() as i32;
            num_tokens += match &msg.content {
                openai::types::ChatCompletionRequestUserMessageContent::Text(text) => {
                    tokenizer.encode_with_special_tokens(text).len()
                }
                openai::types::ChatCompletionRequestUserMessageContent::Array(texts) => texts
                    .iter()
                    .map(|text| match text {
                        openai::types::ChatCompletionRequestMessageContentPart::Text(text) => {
                            tokenizer.encode_with_special_tokens(&text.text).len()
                        }
                        // TODO: handle image token counts
                        openai::types::ChatCompletionRequestMessageContentPart::ImageUrl(_) => 0,
                    })
                    .sum::<usize>(),
            } as i32;
            if let Some(name) = &msg.name {
                num_tokens += tokenizer.encode_with_special_tokens(name).len() as i32;
                num_tokens += tokens_per_name;
            }
        }
        openai::types::ChatCompletionRequestMessage::Assistant(msg) => {
            num_tokens += tokenizer.encode_with_special_tokens("assistant").len() as i32;
            num_tokens += tokenizer
                .encode_with_special_tokens(
                    msg.content.as_ref().map(String::as_str).unwrap_or_default(),
                )
                .len() as i32;
            // TODO: handle these Tool and Function
            if let Some(name) = &msg.name {
                num_tokens += tokenizer.encode_with_special_tokens(name).len() as i32;
                num_tokens += tokens_per_name;
            }
        }
        // TODO: handle these Tool and Function
        openai::types::ChatCompletionRequestMessage::Tool(_) => {}
        openai::types::ChatCompletionRequestMessage::Function(_) => {}
    }
    num_tokens += tokens_per_message;
    num_tokens
}
