//! Chat tokenization.
mod image;
mod remote_image_size;

use async_openai_types::types::*;
use data_url::DataUrl;
use hyper::Uri;
use std::{str::FromStr, sync::LazyLock};
use tiktoken_rs::{cl100k_base, o200k_base, tokenizer::Tokenizer, CoreBPE};

use crate::TEXT_BYTES_CAP;
use image::{ImagePricingInfo, PricingParams, MODEL_TO_IMAGE_PRICING_PARAM};
use remote_image_size::remote_image_size;

static TOKENIZERS: LazyLock<[(Tokenizer, CoreBPE); 2]> = LazyLock::new(|| {
    [
        (Tokenizer::O200kBase, o200k_base().unwrap()),
        (Tokenizer::Cl100kBase, cl100k_base().unwrap()),
    ]
});

pub fn get_token_counter(model: &str) -> Result<TokenCounter, &'static str> {
    let tokenizer = if model == "chatgpt-4o-latest" {
        Tokenizer::O200kBase
    } else {
        let Some(tokenizer) = tiktoken_rs::tokenizer::get_tokenizer(model) else {
            return Err("model not found");
        };
        tokenizer
    };

    let Some(core) = TOKENIZERS
        .iter()
        .find_map(|(t, m)| if t == &tokenizer { Some(m) } else { None })
    else {
        return Err("not a chat model");
    };
    let (tokens_per_message, tokens_per_name, extra) = if model.starts_with("gpt-3.5") {
        (
            4,  // every message follows <im_start>{role/name}\n{content}<im_end>\n
            -1, // if there's a name, the role is omitted
            0,
        )
    } else {
        (3, 1, 3)
    };
    let image_pricing_params = MODEL_TO_IMAGE_PRICING_PARAM
        .iter()
        .find_map(|(name, param)| {
            if model.starts_with(name) {
                Some(param)
            } else {
                None
            }
        });
    Ok(TokenCounter {
        tokens_per_message,
        tokens_per_name,
        extra,
        image_pricing_params,
        core,
    })
}

pub struct TokenCounter {
    tokens_per_message: i32,
    tokens_per_name: i32,
    extra: i32,
    image_pricing_params: Option<&'static PricingParams>,
    core: &'static CoreBPE,
}

pub enum TokenCountInfo<'a> {
    Text(&'a str),
    Role(&'static str),
    Image(ImagePricingInfo),
    TokenPerName,
    TokenPerMessage,
}

impl<'a> TokenCountInfo<'a> {
    fn token_count(&self, counter: &TokenCounter) -> Result<i32, &'static str> {
        match self {
            TokenCountInfo::Text(text) => {
                Ok(counter.core.encode_with_special_tokens(text).len() as i32)
            }
            TokenCountInfo::Role(role) => {
                Ok(counter.core.encode_with_special_tokens(role).len() as i32)
            }
            TokenCountInfo::Image(pricing_info) => {
                let Some(params) = &counter.image_pricing_params else {
                    return Err("currently only gpt-4o and gpt-4o-mini support image input");
                };
                Ok(pricing_info.compute_token(params) as i32)
            }
            TokenCountInfo::TokenPerName => Ok(counter.tokens_per_name),
            TokenCountInfo::TokenPerMessage => Ok(counter.tokens_per_message),
        }
    }
}

pub struct TokenCount {
    pub token_count: u32,
    pub image_count: u32,
}

impl TokenCounter {
    pub async fn count_token(
        self,
        request: CreateChatCompletionRequest,
    ) -> Result<(CreateChatCompletionRequest, TokenCount), &'static str> {
        // CPU intensive.
        let exec_result = tokio::task::spawn_blocking(move || {
            let mut token_count = 0i32;
            let mut image_count = 0u32;
            let mut total_text_bytes = 0usize;
            for msg in &request.messages {
                let (token, image) = token_count_per_message(&self, msg, &mut total_text_bytes)?;
                token_count += token;
                image_count += image;
            }
            Ok::<_, &'static str>((
                request,
                TokenCount {
                    token_count: (token_count + self.extra) as u32,
                    image_count,
                },
            ))
        })
        .await;
        match exec_result {
            Ok(result) => result,
            Err(e) => {
                log::error!("error counting tokens: {}", e);
                Err("error joining token counting task")
            }
        }
    }
}

pub fn token_count_per_message(
    counter: &TokenCounter,
    msg: &ChatCompletionRequestMessage,
    total_text_bytes: &mut usize,
) -> Result<(i32, u32), &'static str> {
    let mut tokens = 0;
    let mut images = 0;
    match msg {
        ChatCompletionRequestMessage::System(msg) => {
            tokens += (TokenCountInfo::Role("system")).token_count(counter)?;
            match &msg.content {
                ChatCompletionRequestSystemMessageContent::Text(text) => {
                    check_text_bytes(total_text_bytes, text)?;
                    tokens += (TokenCountInfo::Text(text)).token_count(counter)?;
                }
                ChatCompletionRequestSystemMessageContent::Array(texts) => {
                    for text in texts {
                        match text {
                            ChatCompletionRequestSystemMessageContentPart::Text(text) => {
                                check_text_bytes(total_text_bytes, &text.text)?;
                                tokens += TokenCountInfo::Text(&text.text).token_count(counter)?
                            }
                        }
                    }
                }
            };
            if let Some(name) = &msg.name {
                check_text_bytes(total_text_bytes, name)?;
                tokens += (TokenCountInfo::Text(name)).token_count(counter)?;
                tokens += (TokenCountInfo::TokenPerName).token_count(counter)?;
            }
        }
        ChatCompletionRequestMessage::User(msg) => {
            tokens += (TokenCountInfo::Role("user")).token_count(counter)?;
            match &msg.content {
                ChatCompletionRequestUserMessageContent::Text(text) => {
                    check_text_bytes(total_text_bytes, text)?;
                    tokens += (TokenCountInfo::Text(text)).token_count(counter)?;
                }
                ChatCompletionRequestUserMessageContent::Array(texts) => {
                    for text in texts {
                        match text {
                            ChatCompletionRequestUserMessageContentPart::Text(text) => {
                                check_text_bytes(total_text_bytes, &text.text)?;
                                tokens +=
                                    (TokenCountInfo::Text(&text.text)).token_count(counter)?;
                            }
                            ChatCompletionRequestUserMessageContentPart::ImageUrl(url) => {
                                images += 1;
                                if let Ok(data_url) = DataUrl::process(&url.image_url.url) {
                                    tokens +=
                                        TokenCountInfo::Image(ImagePricingInfo::from_data_url(
                                            data_url,
                                            &url.image_url.detail,
                                        )?)
                                        .token_count(counter)?;
                                } else if let Ok(uri) = Uri::from_str(&url.image_url.url) {
                                    tokens += TokenCountInfo::Image(remote_image_size(
                                        &uri.to_string(),
                                        &url.image_url.detail,
                                    )?)
                                    .token_count(counter)?;
                                } else {
                                    return Err("invalid image url");
                                }
                            }
                        };
                    }
                }
            };
            if let Some(name) = &msg.name {
                check_text_bytes(total_text_bytes, name)?;
                tokens += (TokenCountInfo::Text(name)).token_count(counter)?;
                tokens += (TokenCountInfo::TokenPerName).token_count(counter)?;
            }
        }
        ChatCompletionRequestMessage::Assistant(msg) => {
            tokens += (TokenCountInfo::Role("assistant")).token_count(counter)?;
            match &msg.content {
                Some(ChatCompletionRequestAssistantMessageContent::Text(text)) => {
                    check_text_bytes(total_text_bytes, text)?;
                    tokens += (TokenCountInfo::Text(text)).token_count(counter)?;
                }
                Some(ChatCompletionRequestAssistantMessageContent::Array(texts)) => {
                    for text in texts {
                        match text {
                            ChatCompletionRequestAssistantMessageContentPart::Text(text) => {
                                check_text_bytes(total_text_bytes, &text.text)?;
                                tokens +=
                                    (TokenCountInfo::Text(&text.text)).token_count(counter)?;
                            }
                            ChatCompletionRequestAssistantMessageContentPart::Refusal(text) => {
                                check_text_bytes(total_text_bytes, &text.refusal)?;
                                tokens +=
                                    (TokenCountInfo::Text(&text.refusal)).token_count(counter)?;
                            }
                        }
                    }
                }
                None => {}
            };
            if let Some(name) = &msg.name {
                check_text_bytes(total_text_bytes, name)?;
                tokens += (TokenCountInfo::Text(name)).token_count(counter)?;
                tokens += (TokenCountInfo::TokenPerName).token_count(counter)?;
            }
        }
        ChatCompletionRequestMessage::Tool(tool) => {
            tokens += (TokenCountInfo::Role("tool")).token_count(counter)?;
            match &tool.content {
                ChatCompletionRequestToolMessageContent::Text(text) => {
                    check_text_bytes(total_text_bytes, text)?;
                    tokens += (TokenCountInfo::Text(text)).token_count(counter)?;
                }
                ChatCompletionRequestToolMessageContent::Array(texts) => {
                    for text in texts {
                        match text {
                            ChatCompletionRequestToolMessageContentPart::Text(text) => {
                                check_text_bytes(total_text_bytes, &text.text)?;
                                tokens +=
                                    (TokenCountInfo::Text(&text.text)).token_count(counter)?;
                            }
                        }
                    }
                }
            };
            // TODO: this maybe inaccurate
            check_text_bytes(total_text_bytes, &tool.tool_call_id)?;
            tokens += (TokenCountInfo::Text(&tool.tool_call_id)).token_count(counter)?;
            tokens += (TokenCountInfo::TokenPerName).token_count(counter)?;
        }
        ChatCompletionRequestMessage::Function(function) => {
            tokens += (TokenCountInfo::Role("function")).token_count(counter)?;
            if let Some(c) = &function.content {
                check_text_bytes(total_text_bytes, c)?;
                tokens += TokenCountInfo::Text(c).token_count(counter)?;
            }
            // TODO: this maybe inaccurate
            check_text_bytes(total_text_bytes, &function.name)?;
            tokens += (TokenCountInfo::Text(&function.name)).token_count(counter)?;
            tokens += (TokenCountInfo::TokenPerName).token_count(counter)?;
        }
    }
    tokens += (TokenCountInfo::TokenPerMessage).token_count(counter)?;
    Ok((tokens, images))
}

fn check_text_bytes(text_bytes: &mut usize, text: &str) -> Result<(), &'static str> {
    *text_bytes += text.len();
    if *text_bytes > TEXT_BYTES_CAP {
        return Err("text too large");
    }
    Ok(())
}
