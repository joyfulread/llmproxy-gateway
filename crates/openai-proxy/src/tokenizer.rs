use std::sync::LazyLock;

use data_url::DataUrl;
use openai::{chat::CreateChatCompletionRequest, types::*};
use tiktoken_rs::{cl100k_base, o200k_base, tokenizer::Tokenizer, CoreBPE};

use crate::image::{
    ImagePricingInfo, PricingParams, GPT_4O_MINI_PRICING_PARAMS, GPT_4O_PRICING_PARAMS,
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
    ("gpt-4o-2024-05-13", GPT_4O_PRICING_PARAMS),
    ("gpt-4o", GPT_4O_PRICING_PARAMS),
];

pub fn count_prompt_token(
    model: &str,
    request: &CreateChatCompletionRequest,
) -> Result<i32, &'static str> {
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
    // CPU intensive.
    tokio::task::block_in_place(|| {
        let mut token_count = 0;
        for msg in &request.messages {
            token_count += count_msg_token(model, tokens_per_message, tokens_per_name, core, msg)?;
        }
        Ok(token_count + extra)
    })
}

fn count_msg_token(
    model: &str,
    tokens_per_message: i32,
    tokens_per_name: i32,
    core: &CoreBPE,
    msg: &ChatCompletionRequestMessage,
) -> Result<i32, &'static str> {
    let mut num_tokens = 0i32;
    match msg {
        ChatCompletionRequestMessage::System(msg) => {
            num_tokens += core.encode_with_special_tokens("system").len() as i32;
            num_tokens += match &msg.content {
                ChatCompletionRequestSystemMessageContent::Text(text) => {
                    core.encode_with_special_tokens(text).len()
                }
                ChatCompletionRequestSystemMessageContent::Array(texts) => texts
                    .iter()
                    .map(|text| match text {
                        ChatCompletionRequestSystemMessageContentPart::Text(text) => {
                            core.encode_with_special_tokens(&text.text).len()
                        }
                    })
                    .sum::<usize>(),
            } as i32;
            if let Some(name) = &msg.name {
                num_tokens += core.encode_with_special_tokens(name).len() as i32;
                num_tokens += tokens_per_name;
            }
        }
        ChatCompletionRequestMessage::User(msg) => {
            num_tokens += core.encode_with_special_tokens("user").len() as i32;
            num_tokens += match &msg.content {
                ChatCompletionRequestUserMessageContent::Text(text) => {
                    core.encode_with_special_tokens(text).len()
                }
                ChatCompletionRequestUserMessageContent::Array(texts) => {
                    let mut message_tokens = 0;
                    for text in texts {
                        message_tokens += match text {
                            ChatCompletionRequestUserMessageContentPart::Text(text) => {
                                core.encode_with_special_tokens(&text.text).len()
                            }
                            // https://platform.openai.com/docs/guides/vision, 85 token for low, 170 for high.
                            ChatCompletionRequestUserMessageContentPart::ImageUrl(url) => {
                                let Some(pricing) = MODEL_TO_IMAGE_PRICING_PARAM.iter().find_map(
                                    |(name, param)| {
                                        if *name == model {
                                            Some(param)
                                        } else {
                                            None
                                        }
                                    },
                                ) else {
                                    return Err("model not found");
                                };
                                // TODO: support non data url.
                                let data_url =
                                    DataUrl::process(&url.image_url.url).map_err(|_| "TODO")?;
                                ImagePricingInfo::from_data_utl(data_url, &url.image_url.detail)?
                                    .compute_token(pricing) as usize
                            }
                        };
                    }
                    message_tokens
                }
            } as i32;
            if let Some(name) = &msg.name {
                num_tokens += core.encode_with_special_tokens(name).len() as i32;
                num_tokens += tokens_per_name;
            }
        }
        ChatCompletionRequestMessage::Assistant(msg) => {
            num_tokens += core.encode_with_special_tokens("assistant").len() as i32;
            num_tokens += match &msg.content {
                Some(ChatCompletionRequestAssistantMessageContent::Text(text)) => {
                    core.encode_with_special_tokens(text).len()
                }
                Some(ChatCompletionRequestAssistantMessageContent::Array(texts)) => texts
                    .iter()
                    .map(|text| match text {
                        ChatCompletionRequestAssistantMessageContentPart::Text(text) => {
                            core.encode_with_special_tokens(&text.text).len()
                        }
                        ChatCompletionRequestAssistantMessageContentPart::Refusal(text) => {
                            core.encode_with_special_tokens(&text.refusal).len()
                        }
                    })
                    .sum::<usize>(),
                None => 0,
            } as i32;
            if let Some(name) = &msg.name {
                num_tokens += core.encode_with_special_tokens(name).len() as i32;
                num_tokens += tokens_per_name;
            }
        }
        ChatCompletionRequestMessage::Tool(tool) => {
            num_tokens += core.encode_with_special_tokens("tool").len() as i32;
            num_tokens += match &tool.content {
                ChatCompletionRequestToolMessageContent::Text(text) => {
                    core.encode_with_special_tokens(text).len()
                }
                ChatCompletionRequestToolMessageContent::Array(texts) => texts
                    .iter()
                    .map(|text| match text {
                        ChatCompletionRequestToolMessageContentPart::Text(text) => {
                            core.encode_with_special_tokens(&text.text).len()
                        }
                    })
                    .sum::<usize>(),
            } as i32;
            // TODO: this maybe inaccurate
            num_tokens += core.encode_with_special_tokens(&tool.tool_call_id).len() as i32;
            num_tokens += tokens_per_name;
        }
        ChatCompletionRequestMessage::Function(function) => {
            num_tokens += core.encode_with_special_tokens("function").len() as i32;
            num_tokens += function
                .content
                .as_ref()
                .map(|c| core.encode_with_special_tokens(c).len())
                .unwrap_or(0) as i32;
            // TODO: this maybe inaccurate
            num_tokens += core.encode_with_special_tokens(&function.name).len() as i32;
            num_tokens += tokens_per_name;
        }
    }
    num_tokens += tokens_per_message;
    Ok(num_tokens)
}
