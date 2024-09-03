use crate::{client::Client, error::OpenAIError};
use async_openai::config::Config;
pub use async_openai::types::{
    CreateChatCompletionRequest, CreateChatCompletionResponse, CreateChatCompletionStreamResponse,
};
use eventsource_stream::Event;
use futures::Stream;
use hyper::{
    body::{Body, Incoming},
    Response,
};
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
pub struct Chat<'c, B, H: HttpClient<B>, C: Config> {
    client: &'c Client<B, H, C>,
}

impl<'c, B, H: HttpClient<B>, C: Config> Chat<'c, B, H, C>
where
    B: Body + Send + 'static + Unpin + Default,
{
    pub fn new(client: &'c Client<B, H, C>) -> Self {
        Self { client }
    }

    /// Creates a model response for the given chat conversation.
    pub async fn create_raw(&self, request: B) -> Result<Response<Incoming>, OpenAIError> {
        self.client.post_request("/chat/completions", request).await
    }
}
