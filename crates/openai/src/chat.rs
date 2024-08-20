use crate::{client::Client, error::OpenAIError};
use async_openai::config::Config;
pub use async_openai::types::{
    CreateChatCompletionRequest, CreateChatCompletionResponse, CreateChatCompletionStreamResponse,
};
use eventsource_stream::Event;
use futures::Stream;
use http_body_util::Full;
use hyper::body::Bytes;
use quic_proxy::HttpClient;
use std::pin::Pin;

pub type ChatCompletionResponseStream = Pin<
    Box<
        dyn Stream<Item = Result<(Option<CreateChatCompletionStreamResponse>, Event), OpenAIError>>
            + Send,
    >,
>;

/// Given a list of messages comprising a conversation, the model will return a response.
///
/// Related guide: [Chat completions](https://platform.openai.com//docs/guides/text-generation)
pub struct Chat<'c, H: HttpClient<Full<Bytes>>, C: Config> {
    client: &'c Client<H, C>,
}

impl<'c, H: HttpClient<Full<Bytes>>, C: Config> Chat<'c, H, C> {
    pub fn new(client: &'c Client<H, C>) -> Self {
        Self { client }
    }

    /// Creates a model response for the given chat conversation.
    pub async fn create(
        &self,
        request: CreateChatCompletionRequest,
    ) -> Result<(CreateChatCompletionResponse, Bytes), OpenAIError> {
        if request.stream.is_some() && request.stream.unwrap() {
            return Err(OpenAIError::InvalidArgument(
                "When stream is true, use Chat::create_stream".into(),
            ));
        }
        self.client.post("/chat/completions", request).await
    }

    /// Creates a completion for the chat message
    ///
    /// partial message deltas will be sent, like in ChatGPT. Tokens will be sent as data-only [server-sent events](https://developer.mozilla.org/en-US/docs/Web/API/Server-sent_events/Using_server-sent_events#Event_stream_format) as they become available, with the stream terminated by a `data: [DONE]` message.
    ///
    /// [ChatCompletionResponseStream] is a parsed SSE stream until a \[DONE\] is received from server.
    pub async fn create_stream(
        &self,
        mut request: CreateChatCompletionRequest,
    ) -> Result<ChatCompletionResponseStream, OpenAIError> {
        if request.stream.is_some() && !request.stream.unwrap() {
            return Err(OpenAIError::InvalidArgument(
                "When stream is false, use Chat::create".into(),
            ));
        }

        request.stream = Some(true);

        Ok(self.client.post_stream("/chat/completions", request).await)
    }
}
