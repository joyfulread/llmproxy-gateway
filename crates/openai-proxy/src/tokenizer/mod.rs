//! Chat tokenization.
mod image;
mod remote_image_size;

use data_url::DataUrl;
use reqwest::Url;
use std::{io, str::FromStr, sync::LazyLock};
use tiktoken_rs::{cl100k_base, o200k_base, tokenizer::Tokenizer, CoreBPE};

use crate::openai::types::*;
use crate::{parser::io::json_parse_error, BLOCKING_CLIENT, TEXT_BYTES_CAP};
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

pub enum TokenCountInfo {
    Text(String),
    Role(&'static str),
    Image(ImagePricingInfo),
    TokenPerName,
    TokenPerMessage,
}

pub struct TokenCount {
    pub token_count: u32,
    pub image_count: u32,
}

impl TokenCounter {
    pub async fn count_token(
        &self,
        token_count_info: &[TokenCountInfo],
    ) -> Result<TokenCount, &'static str> {
        // CPU intensive.
        tokio::task::block_in_place(|| {
            let mut token_count = 0i32;
            let mut image_count = 0u32;
            for info in token_count_info {
                match info {
                    TokenCountInfo::Text(text) => {
                        token_count += self.core.encode_with_special_tokens(text).len() as i32
                    }
                    TokenCountInfo::Role(role) => {
                        token_count += self.core.encode_with_special_tokens(role).len() as i32
                    }
                    TokenCountInfo::Image(pricing_info) => {
                        let Some(params) = &self.image_pricing_params else {
                            return Err(
                                "currently only gpt-4o and gpt-4o-mini support image input",
                            );
                        };
                        token_count += pricing_info.compute_token(params) as i32;
                        image_count += 1;
                    }
                    TokenCountInfo::TokenPerName => token_count += self.tokens_per_name,
                    TokenCountInfo::TokenPerMessage => token_count += self.tokens_per_message,
                }
            }
            Ok(TokenCount {
                token_count: (token_count + self.extra) as u32,
                image_count,
            })
        })
    }
}

fn check_text_bytes(text_bytes: &mut usize, text: &str) -> Result<(), io::Error> {
    *text_bytes += text.len();
    if *text_bytes > TEXT_BYTES_CAP {
        return Err(json_parse_error("text too large"));
    }
    Ok(())
}

pub fn token_count_info(
    token_count_info: &mut Vec<TokenCountInfo>,
    msg: ChatCompletionRequestMessage,
    text_bytes: &mut usize,
) -> Result<(), io::Error> {
    match msg {
        ChatCompletionRequestMessage::System(msg) => {
            token_count_info.push(TokenCountInfo::Role("system"));
            match msg.content {
                ChatCompletionRequestSystemMessageContent::Text(text) => {
                    check_text_bytes(text_bytes, &text)?;
                    token_count_info.push(TokenCountInfo::Text(text.into_owned()));
                }
                ChatCompletionRequestSystemMessageContent::Array(texts) => {
                    for text in texts {
                        match text {
                            ChatCompletionRequestSystemMessageContentPart::Text(text) => {
                                check_text_bytes(text_bytes, &text.text)?;
                                token_count_info.push(TokenCountInfo::Text(text.text.into_owned()))
                            }
                        }
                    }
                }
            };
            if let Some(name) = msg.name {
                check_text_bytes(text_bytes, &name)?;
                token_count_info.push(TokenCountInfo::Text(name.into_owned()));
                token_count_info.push(TokenCountInfo::TokenPerName);
            }
        }
        ChatCompletionRequestMessage::User(msg) => {
            token_count_info.push(TokenCountInfo::Role("user"));
            match msg.content {
                ChatCompletionRequestUserMessageContent::Text(text) => {
                    check_text_bytes(text_bytes, &text)?;
                    token_count_info.push(TokenCountInfo::Text(text.into_owned()));
                }
                ChatCompletionRequestUserMessageContent::Array(texts) => {
                    for text in texts {
                        match text {
                            ChatCompletionRequestUserMessageContentPart::Text(text) => {
                                check_text_bytes(text_bytes, &text.text)?;
                                token_count_info.push(TokenCountInfo::Text(text.text.into_owned()));
                            }
                            ChatCompletionRequestUserMessageContentPart::ImageUrl(url) => {
                                if let Ok(data_url) = DataUrl::process(&url.image_url.url) {
                                    token_count_info.push(TokenCountInfo::Image(
                                        ImagePricingInfo::from_data_utl(
                                            data_url,
                                            &url.image_url.detail,
                                        )
                                        .map_err(json_parse_error)?,
                                    ));
                                } else if let Ok(uri) = Url::from_str(&url.image_url.url) {
                                    token_count_info.push(TokenCountInfo::Image(
                                        remote_image_size(
                                            &BLOCKING_CLIENT,
                                            uri,
                                            &url.image_url.detail,
                                        )
                                        .map_err(json_parse_error)?,
                                    ));
                                } else {
                                    return Err(json_parse_error("invalid image url"));
                                }
                            }
                        };
                    }
                }
            };
            if let Some(name) = msg.name {
                check_text_bytes(text_bytes, &name)?;
                token_count_info.push(TokenCountInfo::Text(name.into_owned()));
                token_count_info.push(TokenCountInfo::TokenPerName);
            }
        }
        ChatCompletionRequestMessage::Assistant(msg) => {
            token_count_info.push(TokenCountInfo::Role("assistant"));
            match msg.content {
                Some(ChatCompletionRequestAssistantMessageContent::Text(text)) => {
                    check_text_bytes(text_bytes, &text)?;
                    token_count_info.push(TokenCountInfo::Text(text.into_owned()));
                }
                Some(ChatCompletionRequestAssistantMessageContent::Array(texts)) => {
                    for text in texts {
                        match text {
                            ChatCompletionRequestAssistantMessageContentPart::Text(text) => {
                                check_text_bytes(text_bytes, &text.text)?;
                                token_count_info.push(TokenCountInfo::Text(text.text.into_owned()));
                            }
                            ChatCompletionRequestAssistantMessageContentPart::Refusal(text) => {
                                check_text_bytes(text_bytes, &text.refusal)?;
                                token_count_info
                                    .push(TokenCountInfo::Text(text.refusal.into_owned()));
                            }
                        }
                    }
                }
                None => {}
            };
            if let Some(name) = msg.name {
                check_text_bytes(text_bytes, &name)?;
                token_count_info.push(TokenCountInfo::Text(name.into_owned()));
                token_count_info.push(TokenCountInfo::TokenPerName);
            }
        }
        ChatCompletionRequestMessage::Tool(tool) => {
            token_count_info.push(TokenCountInfo::Role("tool"));
            match tool.content {
                ChatCompletionRequestToolMessageContent::Text(text) => {
                    check_text_bytes(text_bytes, &text)?;
                    token_count_info.push(TokenCountInfo::Text(text.into_owned()));
                }
                ChatCompletionRequestToolMessageContent::Array(texts) => {
                    for text in texts {
                        match text {
                            ChatCompletionRequestToolMessageContentPart::Text(text) => {
                                check_text_bytes(text_bytes, &text.text)?;
                                token_count_info.push(TokenCountInfo::Text(text.text.into_owned()));
                            }
                        }
                    }
                }
            };
            // TODO: this maybe inaccurate
            check_text_bytes(text_bytes, &tool.tool_call_id)?;
            token_count_info.push(TokenCountInfo::Text(tool.tool_call_id.into_owned()));
            token_count_info.push(TokenCountInfo::TokenPerName);
        }
        ChatCompletionRequestMessage::Function(function) => {
            token_count_info.push(TokenCountInfo::Role("function"));
            if let Some(c) = function.content {
                check_text_bytes(text_bytes, &c)?;
                token_count_info.push(TokenCountInfo::Text(c.into_owned()))
            }
            // TODO: this maybe inaccurate
            check_text_bytes(text_bytes, &function.name)?;
            token_count_info.push(TokenCountInfo::Text(function.name.into_owned()));
            token_count_info.push(TokenCountInfo::TokenPerName);
        }
    }
    token_count_info.push(TokenCountInfo::TokenPerMessage);
    Ok(())
}
