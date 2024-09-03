use data_url::DataUrl;
use std::{io, sync::LazyLock};
use tiktoken_rs::{cl100k_base, o200k_base, tokenizer::Tokenizer, CoreBPE};

use crate::{
    image::{ImagePricingInfo, PricingParams, GPT_4O_MINI_PRICING_PARAMS, GPT_4O_PRICING_PARAMS},
    parser::{fields::proto::*, io::json_parse_error},
};

static TOKENIZERS: LazyLock<[(Tokenizer, CoreBPE); 2]> = LazyLock::new(|| {
    [
        (Tokenizer::O200kBase, o200k_base().unwrap()),
        (Tokenizer::Cl100kBase, cl100k_base().unwrap()),
    ]
});

// These are models that support
const MODEL_TO_IMAGE_PRICING_PARAM: &[(&str, PricingParams)] = &[
    ("gpt-4o-mini", GPT_4O_MINI_PRICING_PARAMS),
    ("gpt-4o", GPT_4O_PRICING_PARAMS),
];

pub fn get_token_counter(model: &str) -> Result<TokenCounter, &'static str> {
    let Some(tokenizer) = tiktoken_rs::tokenizer::get_tokenizer(model) else {
        return Err("model not found");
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

impl TokenCounter {
    pub async fn count_token(
        &self,
        token_count_info: Vec<TokenCountInfo>,
    ) -> Result<i32, &'static str> {
        // CPU intensive.
        tokio::task::block_in_place(|| {
            let mut token_count = 0i32;
            for info in token_count_info {
                match info {
                    TokenCountInfo::Text(text) => {
                        token_count += self.core.encode_with_special_tokens(&text).len() as i32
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
                        token_count += pricing_info.compute_token(params) as i32
                    }
                    TokenCountInfo::TokenPerName => token_count += self.tokens_per_name,
                    TokenCountInfo::TokenPerMessage => token_count += self.tokens_per_message,
                }
            }
            Ok(token_count + self.extra)
        })
    }
}

pub fn token_count_info(
    token_count_info: &mut Vec<TokenCountInfo>,
    msg: ChatCompletionRequestMessage,
) -> Result<(), io::Error> {
    match msg {
        ChatCompletionRequestMessage::System(msg) => {
            token_count_info.push(TokenCountInfo::Role("system"));
            match &msg.content {
                ChatCompletionRequestSystemMessageContent::Text(text) => {
                    token_count_info.push(TokenCountInfo::Text(text.to_string()));
                }
                ChatCompletionRequestSystemMessageContent::Array(texts) => {
                    texts.iter().for_each(|text| match text {
                        ChatCompletionRequestSystemMessageContentPart::Text(text) => {
                            token_count_info.push(TokenCountInfo::Text(text.text.to_string()))
                        }
                    })
                }
            };
            if let Some(name) = &msg.name {
                token_count_info.push(TokenCountInfo::Text(name.to_string()));
                token_count_info.push(TokenCountInfo::TokenPerName);
            }
        }
        ChatCompletionRequestMessage::User(msg) => {
            token_count_info.push(TokenCountInfo::Role("user"));
            match &msg.content {
                ChatCompletionRequestUserMessageContent::Text(text) => {
                    token_count_info.push(TokenCountInfo::Text(text.to_string()));
                }
                ChatCompletionRequestUserMessageContent::Array(texts) => {
                    for text in texts {
                        match text {
                            ChatCompletionRequestUserMessageContentPart::Text(text) => {
                                token_count_info.push(TokenCountInfo::Text(text.text.to_string()));
                            }
                            // https://platform.openai.com/docs/guides/vision, 85 token for low, 170 for high.
                            ChatCompletionRequestUserMessageContentPart::ImageUrl(url) => {
                                // TODO: support non data url.
                                let data_url = DataUrl::process(&url.image_url.url)
                                    .map_err(json_parse_error)?;
                                token_count_info.push(TokenCountInfo::Image(
                                    ImagePricingInfo::from_data_utl(
                                        data_url,
                                        &url.image_url.detail,
                                    )
                                    .expect("TODO: deal with this"),
                                ));
                            }
                        };
                    }
                }
            };
            if let Some(name) = &msg.name {
                token_count_info.push(TokenCountInfo::Text(name.to_string()));
                token_count_info.push(TokenCountInfo::TokenPerName);
            }
        }
        ChatCompletionRequestMessage::Assistant(msg) => {
            token_count_info.push(TokenCountInfo::Role("assistant"));
            match &msg.content {
                Some(ChatCompletionRequestAssistantMessageContent::Text(text)) => {
                    token_count_info.push(TokenCountInfo::Text(text.to_string()));
                }
                Some(ChatCompletionRequestAssistantMessageContent::Array(texts)) => {
                    texts.iter().for_each(|text| match text {
                        ChatCompletionRequestAssistantMessageContentPart::Text(text) => {
                            token_count_info.push(TokenCountInfo::Text(text.text.to_string()));
                        }
                        ChatCompletionRequestAssistantMessageContentPart::Refusal(text) => {
                            token_count_info.push(TokenCountInfo::Text(text.refusal.to_string()));
                        }
                    })
                }
                None => {}
            };
            if let Some(name) = &msg.name {
                token_count_info.push(TokenCountInfo::Text(name.to_string()));
                token_count_info.push(TokenCountInfo::TokenPerName);
            }
        }
        ChatCompletionRequestMessage::Tool(tool) => {
            token_count_info.push(TokenCountInfo::Role("tool"));
            match &tool.content {
                ChatCompletionRequestToolMessageContent::Text(text) => {
                    token_count_info.push(TokenCountInfo::Text(text.to_string()));
                }
                ChatCompletionRequestToolMessageContent::Array(texts) => {
                    texts.iter().for_each(|text| match text {
                        ChatCompletionRequestToolMessageContentPart::Text(text) => {
                            token_count_info.push(TokenCountInfo::Text(text.text.to_string()));
                        }
                    })
                }
            };
            // TODO: this maybe inaccurate
            token_count_info.push(TokenCountInfo::Text(tool.tool_call_id.to_string()));
            token_count_info.push(TokenCountInfo::TokenPerName);
        }
        ChatCompletionRequestMessage::Function(function) => {
            token_count_info.push(TokenCountInfo::Role("function"));
            function
                .content
                .as_ref()
                .map(|c| token_count_info.push(TokenCountInfo::Text(c.to_string())));
            // TODO: this maybe inaccurate
            token_count_info.push(TokenCountInfo::Text(function.name.to_string()));
            token_count_info.push(TokenCountInfo::TokenPerName);
        }
    }
    token_count_info.push(TokenCountInfo::TokenPerMessage);
    Ok(())
}
