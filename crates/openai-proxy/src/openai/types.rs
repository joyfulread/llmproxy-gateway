#![allow(dead_code)]
use std::borrow::Cow;

use serde::{Deserialize, Serialize};

/// [`async_openai::types::CompletionUsage`]
#[derive(Debug, Default, Serialize, Deserialize, Clone)]
pub struct CompletionUsage {
    /// Number of tokens in the prompt.
    pub prompt_tokens: u32,
    /// Number of tokens in the generated completion.
    pub completion_tokens: u32,
    /// Total number of tokens used in the request (prompt + completion).
    pub total_tokens: u32,
}

/// [`async_openai::types::ChatCompletionRequestMessage`]
#[derive(Debug, Deserialize)]
#[serde(tag = "role")]
#[serde(rename_all = "lowercase")]
pub enum ChatCompletionRequestMessage<'a> {
    #[serde(borrow)]
    System(ChatCompletionRequestSystemMessage<'a>),
    #[serde(borrow)]
    User(ChatCompletionRequestUserMessage<'a>),
    #[serde(borrow)]
    Assistant(ChatCompletionRequestAssistantMessage<'a>),
    #[serde(borrow)]
    Tool(ChatCompletionRequestToolMessage<'a>),
    #[serde(borrow)]
    Function(ChatCompletionRequestFunctionMessage<'a>),
}

/*
ChatCompletionRequestSystemMessage
*/

/// [`async_openai::types::ChatCompletionRequestSystemMessage`]
#[derive(Debug, Deserialize)]
pub struct ChatCompletionRequestSystemMessage<'a> {
    #[serde(borrow)]
    pub content: ChatCompletionRequestSystemMessageContent<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(borrow)]
    pub name: Option<Cow<'a, str>>,
}

/// [`async_openai::types::ChatCompletionRequestSystemMessageContent`]
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum ChatCompletionRequestSystemMessageContent<'a> {
    #[serde(borrow)]
    Text(Cow<'a, str>),
    #[serde(borrow)]
    Array(Vec<ChatCompletionRequestSystemMessageContentPart<'a>>),
}

/// [`async_openai::types::ChatCompletionRequestSystemMessageContentPart`]
#[derive(Debug, Deserialize)]
#[serde(tag = "type")]
#[serde(rename_all = "snake_case")]
pub enum ChatCompletionRequestSystemMessageContentPart<'a> {
    #[serde(borrow)]
    Text(ChatCompletionRequestMessageContentPartText<'a>),
}

/// [`async_openai::types::ChatCompletionRequestMessageContentPartText`]
#[derive(Debug, Deserialize)]
pub struct ChatCompletionRequestMessageContentPartText<'a> {
    pub text: Cow<'a, str>,
}

/*
ChatCompletionRequestUserMessage
*/

/// [`async_openai::types::ChatCompletionRequestUserMessage`]
#[derive(Debug, Deserialize)]
pub struct ChatCompletionRequestUserMessage<'a> {
    #[serde(borrow)]
    pub content: ChatCompletionRequestUserMessageContent<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(borrow)]
    pub name: Option<Cow<'a, str>>,
}

/// [`async_openai::types::ChatCompletionRequestUserMessageContent`]
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum ChatCompletionRequestUserMessageContent<'a> {
    #[serde(borrow)]
    Text(Cow<'a, str>),
    #[serde(borrow)]
    Array(Vec<ChatCompletionRequestUserMessageContentPart<'a>>),
}

/// [`async_openai::types::ChatCompletionRequestUserMessageContentPart`]
#[derive(Debug, Deserialize)]
#[serde(tag = "type")]
#[serde(rename_all = "snake_case")]
pub enum ChatCompletionRequestUserMessageContentPart<'a> {
    #[serde(borrow)]
    Text(ChatCompletionRequestMessageContentPartText<'a>),
    #[serde(borrow)]
    ImageUrl(ChatCompletionRequestMessageContentPartImage<'a>),
}

/// [`async_openai::types::ChatCompletionRequestMessageContentPartImage`]
#[derive(Debug, Deserialize)]
pub struct ChatCompletionRequestMessageContentPartImage<'a> {
    #[serde(borrow)]
    pub image_url: ImageUrl<'a>,
}

/// [`async_openai::types::ImageUrl`]
#[derive(Debug, Deserialize)]
pub struct ImageUrl<'a> {
    #[serde(borrow)]
    pub url: Cow<'a, str>,
    pub detail: Option<ImageDetail>,
}

/// [`async_openai::types::ImageDetail`]
#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageDetail {
    Auto,
    Low,
    High,
}

/*
ChatCompletionRequestAssistantMessage
*/

/// [`async_openai::types::ChatCompletionRequestAssistantMessage`]
#[derive(Debug, Deserialize)]
pub struct ChatCompletionRequestAssistantMessage<'a> {
    #[serde(borrow)]
    pub content: Option<ChatCompletionRequestAssistantMessageContent<'a>>,
    #[serde(borrow)]
    pub refusal: Option<Cow<'a, str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(borrow)]
    pub name: Option<Cow<'a, str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(borrow)]
    pub tool_calls: Option<Vec<ChatCompletionMessageToolCall<'a>>>,
    #[deprecated]
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(borrow)]
    pub function_call: Option<FunctionCall<'a>>,
}

/// [`async_openai::types::ChatCompletionRequestAssistantMessageContent`]
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum ChatCompletionRequestAssistantMessageContent<'a> {
    #[serde(borrow)]
    Text(Cow<'a, str>),
    #[serde(borrow)]
    Array(Vec<ChatCompletionRequestAssistantMessageContentPart<'a>>),
}

/// [`async_openai::types::ChatCompletionRequestAssistantMessageContentPart`]
#[derive(Debug, Deserialize)]
#[serde(tag = "type")]
#[serde(rename_all = "snake_case")]
pub enum ChatCompletionRequestAssistantMessageContentPart<'a> {
    #[serde(borrow)]
    Text(ChatCompletionRequestMessageContentPartText<'a>),
    #[serde(borrow)]
    Refusal(ChatCompletionRequestMessageContentPartRefusal<'a>),
}

/// [`async_openai::types::ChatCompletionRequestMessageContentPartRefusal`]
#[derive(Debug, Deserialize)]
pub struct ChatCompletionRequestMessageContentPartRefusal<'a> {
    pub refusal: Cow<'a, str>,
}

/// [`async_openai::types::ChatCompletionMessageToolCall`]
#[derive(Debug, Deserialize)]
pub struct ChatCompletionMessageToolCall<'a> {
    pub id: Cow<'a, str>,
    pub r#type: ChatCompletionToolType,
    #[serde(borrow)]
    pub function: FunctionCall<'a>,
}

/// [`async_openai::types::ChatCompletionToolType`]
#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatCompletionToolType {
    Function,
}

/// [`async_openai::types::FunctionCall`]
#[derive(Debug, Deserialize)]
pub struct FunctionCall<'a> {
    pub name: Cow<'a, str>,
    pub arguments: Cow<'a, str>,
}

/*
ChatCompletionRequestToolMessage
*/

/// [`async_openai::types::ChatCompletionRequestToolMessage`]
#[derive(Debug, Deserialize)]
pub struct ChatCompletionRequestToolMessage<'a> {
    /// The contents of the tool message.
    #[serde(borrow)]
    pub content: ChatCompletionRequestToolMessageContent<'a>,
    pub tool_call_id: Cow<'a, str>,
}

/// [`async_openai::types::ChatCompletionRequestToolMessageContent`]
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum ChatCompletionRequestToolMessageContent<'a> {
    #[serde(borrow)]
    Text(Cow<'a, str>),
    #[serde(borrow)]
    Array(Vec<ChatCompletionRequestToolMessageContentPart<'a>>),
}

/// [`async_openai::types::ChatCompletionRequestToolMessageContentPart`]
#[derive(Debug, Deserialize)]
#[serde(tag = "type")]
#[serde(rename_all = "snake_case")]
pub enum ChatCompletionRequestToolMessageContentPart<'a> {
    #[serde(borrow)]
    Text(ChatCompletionRequestMessageContentPartText<'a>),
}

/*
ChatCompletionRequestFunctionMessage
*/

/// [`async_openai::types::ChatCompletionRequestFunctionMessage`]
#[derive(Debug, Deserialize)]
pub struct ChatCompletionRequestFunctionMessage<'a> {
    #[serde(borrow)]
    pub content: Option<Cow<'a, str>>,
    pub name: Cow<'a, str>,
}
