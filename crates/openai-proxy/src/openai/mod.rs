pub mod chat_completion;
pub mod client;
pub mod error;
pub mod types;

use crate::{
    handler::ValidatedInfo,
    openai::error::{map_deserialization_error, OpenAIError},
    AppState,
};
use axum::response::{sse::Event, IntoResponse, Response, Sse};
use eventsource_stream::Eventsource as _;
use http_body_util::BodyExt as _;
use hyper::{
    body::{Bytes, Incoming},
    StatusCode,
};
use serde::Deserialize;
use tokio::sync::mpsc::unbounded_channel;
use tokio_stream::StreamExt as _;
use types::CompletionUsage;

pub async fn handle_openai_response_header(
    incoming: Result<Response<Incoming>, OpenAIError>,
) -> Result<Incoming, Response> {
    // TODO: send limits to key manager.
    incoming
        .map_err(|e| {
            match e {
                OpenAIError::ApiError {
                    code,
                    response,
                    error,
                } => {
                    // API returns 429 also when:
                    // "You exceeded your current quota, please check your plan and billing details."
                    if code == StatusCode::TOO_MANY_REQUESTS
                        && error.r#type != Some("insufficient_quota".to_string())
                    {
                        // TODO: notify key manager of rate limit.
                        log::error!("Rate limited: {}", error.message);
                    }
                    (code, response).into_response()
                }
                e => {
                    log::error!("internal error {}", e);
                    StatusCode::INTERNAL_SERVER_ERROR.into_response()
                }
            }
        })
        .map(|i| i.into_body())
}

pub async fn process_response_body(
    app: &AppState,
    incoming: Incoming,
    validated: ValidatedInfo,
    is_stream: bool,
) -> Response {
    if is_stream {
        process_response_body_stream(app, incoming, validated)
    } else {
        process_response_body_non_stream(app, incoming, validated).await
    }
}

async fn process_response_body_non_stream(
    app: &AppState,
    incoming: Incoming,
    validated: ValidatedInfo,
) -> Response {
    let (usage, bytes) = match get_usage_from_response(incoming).await {
        Ok(rsp) => rsp,
        Err(e) => {
            validated.estimate(app).await;
            log::error!("error reading from openai {}", e);
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    if let Some(usage) = usage.usage {
        validated.unfreeze_and_deduct(app, usage).await;
    } else {
        validated.estimate(app).await;
    }
    (StatusCode::OK, bytes).into_response()
}

/// Streaming SSE from incoming response.
fn process_response_body_stream(
    app: &AppState,
    incoming: Incoming,
    validated: ValidatedInfo,
) -> Response {
    let (s, r) = unbounded_channel();

    let app = app.clone();
    tokio::spawn(async move {
        let mut event_source = incoming.into_data_stream().eventsource();
        let mut validated = Some(validated);
        while let Some(ev) = event_source.next().await {
            match ev {
                Err(e) => {
                    // on error, do not deduct
                    if let Some(validated) = validated.take() {
                        validated.do_not_deduct(&app).await;
                    }
                    let _ = s.send(Err(OpenAIError::StreamError(e.to_string())));
                    break;
                }
                Ok(ev) => {
                    if ev.data == "[DONE]" {
                        let event = Event::default().event(ev.event).id(ev.id).data(ev.data);
                        let _ = s.send(Ok(event));
                        // if no usage is sent on `DONE`, use estimation.
                        if let Some(validated) = validated.take() {
                            validated.estimate(&app).await;
                        }
                        break;
                    }

                    let usage: ChatCompletionUsage = match serde_json::from_str(&ev.data) {
                        Err(e) => {
                            // on error (invalid response from openai), do not deduct
                            if let Some(validated) = validated.take() {
                                validated.do_not_deduct(&app).await;
                            }
                            let _ = s.send(Err(map_deserialization_error(e, ev.data.as_bytes())));
                            break;
                        }
                        Ok(usage) => usage,
                    };

                    if let Some(usage) = usage.usage {
                        if let Some(validated) = validated.take() {
                            validated.unfreeze_and_deduct(&app, usage).await;
                        }
                    }

                    // do not break even if receiver dropped, to complete the request, and send event.
                    let event = Event::default().event(ev.event).id(ev.id).data(ev.data);
                    let _ = s.send(Ok(event));
                }
            }
        }
    });

    Sse::new(tokio_stream::wrappers::UnboundedReceiverStream::new(r)).into_response()
}

#[derive(Deserialize)]
struct ChatCompletionUsage {
    pub usage: Option<CompletionUsage>,
}

/// Deserialize incoming response.
async fn get_usage_from_response(
    body: Incoming,
) -> Result<(ChatCompletionUsage, Bytes), OpenAIError> {
    let bytes = body
        .collect()
        .await
        .map(|c| c.to_bytes())
        .map_err(OpenAIError::RequestHyper)?;

    let response: ChatCompletionUsage = serde_json::from_slice(bytes.as_ref())
        .map_err(|e| map_deserialization_error(e, bytes.as_ref()))?;
    Ok((response, bytes))
}
