pub mod chat_completion;
pub mod client;
pub mod error;
pub mod headers;

use crate::{
    lifecycle::{Finalizable, TxInfoWithRateLimit},
    openai::error::{map_deserialization_error, OpenAIError},
    AppState,
};
use async_openai_types::types::CompletionUsage;
use axum::response::{sse::Event, IntoResponse, Response, Sse};
use eventsource_stream::Eventsource as _;
use headers::RateLimitInfo;
use http_body_util::BodyExt as _;
use hyper::{
    body::{Bytes, Incoming},
    StatusCode,
};
use openai_apikey_manager::OpenAiCredential;
use serde::Deserialize;
use tokio::sync::mpsc::unbounded_channel;
use tokio_stream::StreamExt as _;

pub async fn handle_openai_response_header(
    app: &AppState,
    model: &str,
    cred: OpenAiCredential,
    incoming: Result<Response<Incoming>, OpenAIError>,
) -> Result<Incoming, Response> {
    let response = match incoming {
        Ok(rsp) => rsp,
        Err(e) => match e {
            OpenAIError::ApiError {
                code,
                headers,
                response,
                error,
            } => {
                if let Some(rate_limit_info) = RateLimitInfo::from_header_map(cred, model, &headers)
                {
                    let _ = app.manager_update_rate_limit(&rate_limit_info).await;
                } else {
                    log::error!("Rate limit info not found in headers");
                }
                // API returns 429 also when:
                // "You exceeded your current quota, please check your plan and billing details."
                if code == StatusCode::TOO_MANY_REQUESTS
                    && error.r#type != Some("insufficient_quota".to_string())
                {
                    log::error!("Rate limited: {}", error.message);
                }
                let mut rsp = (code, response).into_response();
                rsp.headers_mut().extend(headers);
                return Err(rsp);
            }
            e => {
                log::error!("internal error {}", e);
                return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
            }
        },
    };

    // send this to api key provider system
    if let Some(rate_limit_info) = RateLimitInfo::from_header_map(cred, model, response.headers()) {
        let _ = app.manager_update_rate_limit(&rate_limit_info).await;
    } else {
        log::error!("Rate limit info not found in headers");
    }

    Ok(response.into_body())
}

pub async fn process_response_body(
    app: &AppState,
    incoming: Incoming,
    is_stream: bool,
    info: TxInfoWithRateLimit,
) -> Response {
    if is_stream {
        process_response_body_stream(app, incoming, info)
    } else {
        process_response_body_non_stream(app, incoming, info).await
    }
}

async fn process_response_body_non_stream(
    app: &AppState,
    incoming: Incoming,
    info: TxInfoWithRateLimit,
) -> Response {
    let (usage, bytes) = match get_usage_from_response(incoming).await {
        Ok(rsp) => rsp,
        Err(e) => {
            info.only_data_usage().finalize(app);
            log::error!("error deserializing usage: {e}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    // insert rate limit info into response
    let mut rsp = (StatusCode::OK, bytes).into_response();
    info.rate_limit_info.insert_header_map(rsp.headers_mut());

    if let Some(usage) = usage.usage {
        info.with_completion_usage(usage).finalize(app);
    } else {
        info.finalize(app);
    }
    rsp
}

/// Streaming SSE from incoming response.
fn process_response_body_stream(
    app: &AppState,
    incoming: Incoming,
    info: TxInfoWithRateLimit,
) -> Response {
    let (s, r) = unbounded_channel();
    let app = app.clone();

    // insert rate limit info into response
    let mut rsp = Sse::new(tokio_stream::wrappers::UnboundedReceiverStream::new(r)).into_response();
    info.rate_limit_info.insert_header_map(rsp.headers_mut());

    let mut state = Some(info);
    tokio::spawn(async move {
        let mut event_source = incoming.into_data_stream().eventsource();
        while let Some(ev) = event_source.next().await {
            match ev {
                Err(e) => {
                    // on error, do not deduct
                    if let Some(s) = state.take() {
                        s.only_data_usage().finalize(&app);
                    }
                    let _ = s.send(Err(OpenAIError::StreamError(e.to_string())));
                    break;
                }
                Ok(ev) => {
                    if ev.data == "[DONE]" {
                        let event = Event::default().event(ev.event).id(ev.id).data(ev.data);
                        let _ = s.send(Ok(event));
                        // if no usage is sent on `DONE`, use estimation.
                        if let Some(s) = state.take() {
                            s.finalize(&app);
                        }
                        break;
                    }

                    let usage: ChatCompletionUsage = match serde_json::from_str(&ev.data) {
                        Err(e) => {
                            // on error (invalid response from openai), do not deduct
                            if let Some(s) = state.take() {
                                s.only_data_usage().finalize(&app)
                            }
                            log::error!("error deserializing usage: {e}");
                            let _ = s.send(Err(map_deserialization_error(e, ev.data.as_bytes())));
                            break;
                        }
                        Ok(usage) => usage,
                    };

                    if let Some(usage) = usage.usage {
                        if let Some(s) = state.take() {
                            s.with_completion_usage(usage).finalize(&app)
                        }
                    }

                    // do not break even if receiver dropped, to complete the request, and send event.
                    let event = Event::default().event(ev.event).id(ev.id).data(ev.data);
                    let _ = s.send(Ok(event));
                }
            }
        }
    });
    rsp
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
