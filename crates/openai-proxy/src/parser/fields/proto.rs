#![allow(dead_code)]
use openai::types::{ChatCompletionToolType, ImageDetail};
use serde::Deserialize;

/// [`openai::types::ChatCompletionRequestMessage`]
#[derive(Debug, Deserialize)]
#[serde(tag = "role")]
#[serde(rename_all = "lowercase")]
pub enum ChatCompletionRequestMessage<'a> {
    #[serde(borrow)]
    System(ChatCompletionRequestSystemMessage<'a>),
    User(ChatCompletionRequestUserMessage<'a>),
    Assistant(ChatCompletionRequestAssistantMessage<'a>),
    Tool(ChatCompletionRequestToolMessage<'a>),
    Function(ChatCompletionRequestFunctionMessage<'a>),
}

/*
ChatCompletionRequestSystemMessage
*/

/// [`openai::types::ChatCompletionRequestSystemMessage`]
#[derive(Debug, Deserialize)]
pub struct ChatCompletionRequestSystemMessage<'a> {
    pub content: ChatCompletionRequestSystemMessageContent<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<&'a str>,
}

/// [`openai::types::ChatCompletionRequestSystemMessageContent`]
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum ChatCompletionRequestSystemMessageContent<'a> {
    Text(&'a str),
    Array(Vec<ChatCompletionRequestSystemMessageContentPart<'a>>),
}

/// [`openai::types::ChatCompletionRequestSystemMessageContentPart`]
#[derive(Debug, Deserialize)]
#[serde(tag = "type")]
#[serde(rename_all = "snake_case")]
pub enum ChatCompletionRequestSystemMessageContentPart<'a> {
    #[serde(borrow)]
    Text(ChatCompletionRequestMessageContentPartText<'a>),
}

/// [`openai::types::ChatCompletionRequestMessageContentPartText`]
#[derive(Debug, Deserialize)]
pub struct ChatCompletionRequestMessageContentPartText<'a> {
    pub text: &'a str,
}

/*
ChatCompletionRequestUserMessage
*/

/// [`openai::types::ChatCompletionRequestUserMessage`]
#[derive(Debug, Deserialize)]
pub struct ChatCompletionRequestUserMessage<'a> {
    pub content: ChatCompletionRequestUserMessageContent<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<&'a str>,
}

/// [`openai::types::ChatCompletionRequestUserMessageContent`]
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum ChatCompletionRequestUserMessageContent<'a> {
    Text(&'a str),
    Array(Vec<ChatCompletionRequestUserMessageContentPart<'a>>),
}

/// [`openai::types::ChatCompletionRequestUserMessageContentPart`]
#[derive(Debug, Deserialize)]
#[serde(tag = "type")]
#[serde(rename_all = "snake_case")]
pub enum ChatCompletionRequestUserMessageContentPart<'a> {
    #[serde(borrow)]
    Text(ChatCompletionRequestMessageContentPartText<'a>),
    ImageUrl(ChatCompletionRequestMessageContentPartImage<'a>),
}

/// [`openai::types::ChatCompletionRequestMessageContentPartImage`]
#[derive(Debug, Deserialize)]
pub struct ChatCompletionRequestMessageContentPartImage<'a> {
    #[serde(borrow)]
    pub image_url: ImageUrl<'a>,
}

/// [`openai::types::ImageUrl`]
#[derive(Debug, Deserialize)]
pub struct ImageUrl<'a> {
    pub url: &'a str,
    pub detail: Option<ImageDetail>,
}

/*
ChatCompletionRequestAssistantMessage
*/

/// [`openai::types::ChatCompletionRequestAssistantMessage`]
#[derive(Debug, Deserialize)]
pub struct ChatCompletionRequestAssistantMessage<'a> {
    pub content: Option<ChatCompletionRequestAssistantMessageContent<'a>>,
    pub refusal: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ChatCompletionMessageToolCall<'a>>>,
    #[deprecated]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub function_call: Option<FunctionCall<'a>>,
}

/// [`openai::types::ChatCompletionRequestAssistantMessageContent`]
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum ChatCompletionRequestAssistantMessageContent<'a> {
    Text(&'a str),
    Array(Vec<ChatCompletionRequestAssistantMessageContentPart<'a>>),
}

/// [`openai::types::ChatCompletionRequestAssistantMessageContentPart`]
#[derive(Debug, Deserialize)]
#[serde(tag = "type")]
#[serde(rename_all = "snake_case")]
pub enum ChatCompletionRequestAssistantMessageContentPart<'a> {
    #[serde(borrow)]
    Text(ChatCompletionRequestMessageContentPartText<'a>),
    Refusal(ChatCompletionRequestMessageContentPartRefusal<'a>),
}

/// [`openai::types::ChatCompletionRequestMessageContentPartRefusal`]
#[derive(Debug, Deserialize)]
pub struct ChatCompletionRequestMessageContentPartRefusal<'a> {
    pub refusal: &'a str,
}

/// [`openai::types::ChatCompletionMessageToolCall`]
#[derive(Debug, Deserialize)]
pub struct ChatCompletionMessageToolCall<'a> {
    pub id: &'a str,
    pub r#type: ChatCompletionToolType,
    pub function: FunctionCall<'a>,
}

/// [`openai::types::FunctionCall`]
#[derive(Debug, Deserialize)]
pub struct FunctionCall<'a> {
    pub name: &'a str,
    pub arguments: &'a str,
}

/*
ChatCompletionRequestToolMessage
*/

/// [`openai::types::ChatCompletionRequestToolMessage`]
#[derive(Debug, Deserialize)]
pub struct ChatCompletionRequestToolMessage<'a> {
    /// The contents of the tool message.
    pub content: ChatCompletionRequestToolMessageContent<'a>,
    pub tool_call_id: &'a str,
}

/// [`openai::types::ChatCompletionRequestToolMessageContent`]
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum ChatCompletionRequestToolMessageContent<'a> {
    /// The text contents of the tool message.
    Text(&'a str),
    /// An array of content parts with a defined type. For tool messages, only type `text` is supported.
    Array(Vec<ChatCompletionRequestToolMessageContentPart<'a>>),
}

/// [`openai::types::ChatCompletionRequestToolMessageContentPart`]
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

/// [`openai::types::ChatCompletionRequestFunctionMessage`]
#[derive(Debug, Deserialize)]
pub struct ChatCompletionRequestFunctionMessage<'a> {
    /// The return value from the function call, to return to the model.
    pub content: Option<&'a str>,
    /// The name of the function to call.
    pub name: &'a str,
}
