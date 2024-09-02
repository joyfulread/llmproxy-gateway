use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct ChatCompletionRequestSystemMessage<'a> {
    #[serde(borrow)]
    pub content: ChatCompletionRequestSystemMessageContent<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum ChatCompletionRequestSystemMessageContent<'a> {
    Text(String),
    #[serde(borrow)]
    Array(Vec<ChatCompletionRequestSystemMessageContentPart<'a>>),
}

#[derive(Debug, Deserialize)]
pub enum ChatCompletionRequestSystemMessageContentPart<'a> {
    #[serde(borrow)]
    Text(ChatCompletionRequestMessageContentPartText<'a>),
}

#[derive(Debug, Deserialize)]
pub struct ChatCompletionRequestMessageContentPartText<'a> {
    pub text: &'a str,
}
