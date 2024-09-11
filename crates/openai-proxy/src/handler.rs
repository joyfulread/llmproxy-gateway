use std::{io, sync::Arc};

use async_openai::types::CompletionUsage;
use axum::{
    body::Body,
    extract::State,
    response::{IntoResponse, Response},
};
use axum_extra::{
    headers::{authorization::Bearer, Authorization},
    TypedHeader,
};
use futures::TryStreamExt as _;
use hyper::{body::Incoming, StatusCode};
use tokio::task::JoinHandle;
use tokio_util::compat::FuturesAsyncReadCompatExt;

use crate::{
    error_responses::*,
    openai::{chat::Chat, error::OpenAIError},
    openai_chat::{handle_openai_response_header, process_response_body},
    parser::{
        chat_completion::ChatCompletionContext,
        io::{new_body, RequestWriter},
        parse_chat_completion, DataUsage, ShouldSend,
    },
    tokenizer::get_token_counter,
    AppState, OpenaiClient,
};

pub type FreezeId = u64;

pub enum CheckQuota {
    Ok(FreezeId),
    InvalidApiKey,
    RateLimit,
    InsufficentBalance,
    InternalError,
}

pub async fn handle_chat_completion(
    State(app): State<AppState>,
    TypedHeader(auth): TypedHeader<Authorization<Bearer>>,
    body: Body,
) -> Response {
    // Check whether the API is active.
    // Concurrency limitation.
    let bearer = auth.token();
    // must ensure that api has a positive balance
    if !app.check_api_key(bearer).await {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    log::debug!("received new chat completion request");

    // Send user request to openai:
    // body -> parser -> openai_response
    // Account for request data usage.
    let openai_client = app.openai_client.clone();
    let (parse_result, data_usage) = proxy_request(body, openai_client).await;
    app.deduct_data_usage(data_usage).await;

    let (openai_response, should_send, context) = match parse_result {
        Ok(next_step) => next_step,
        Err(response) => return response,
    };
    log::debug!("finished request parsing");

    let is_stream = matches!(context.stream, Some(true));

    // Ask upstream service whether the user has enough credit, before finishing request.
    let validated = match validate_premission(&app, bearer, context).await {
        Ok(permissions) => permissions,
        Err(rsp) => return rsp,
    };

    // If validated, confirm to send the remaining request.
    let _ = should_send.confirm(is_stream).await;

    // Await for openai response.
    let Ok(response) = openai_response.await else {
        // TODO: freezeID table should have a timeout (to clean some rare garbage).
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    // Handle openai response error and send rate limit info upstream.
    let incoming = match handle_openai_response_header(response).await {
        Ok(incoming) => incoming,
        Err(err_rsp) => {
            // On error, do not deduct user credit.
            validated.do_not_deduct(&app).await;
            return err_rsp;
        }
    };

    // Process response body.
    process_response_body(&app, incoming, validated, is_stream).await
}

async fn proxy_request(
    body: Body,
    openai_client: Arc<OpenaiClient>,
) -> (
    Result<
        (
            JoinHandle<Result<Response<Incoming>, OpenAIError>>,
            ShouldSend<RequestWriter>,
            ChatCompletionContext,
        ),
        Response,
    >,
    DataUsage,
) {
    const RING_BUF_SIZE: usize = 4096;

    // json-parser -> write -> async-ring-buffer -> buffer -> bytes chunks -> openai
    let (outbound_writer, request_body) = new_body(RING_BUF_SIZE);

    // send request to openai, for this to happen concurrently, must spawn
    let openai_response =
        tokio::spawn(async move { Chat::new(&openai_client).create_raw(request_body).await });

    // user request -> bytes chunk -> async-read -> bufreader -> json-parser
    let inbound_reader = body
        .into_data_stream()
        .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("{e}")))
        .into_async_read()
        .compat();

    // read from user response, parse json, and write to openai
    let (parse_result, data_usage) = parse_chat_completion(inbound_reader, outbound_writer).await;

    // error transformation.
    let result = match parse_result {
        Ok((context, should_send)) => Ok((openai_response, should_send, context)),
        Err(e) => match e.kind() {
            io::ErrorKind::InvalidInput => {
                let error_kind = e.kind();
                if let Some(source) = e.into_inner() {
                    Err((
                        StatusCode::BAD_REQUEST,
                        invalid_json_error(&source.to_string()),
                    )
                        .into_response())
                } else {
                    log::warn!("error while processing input json: {error_kind}");
                    Err(StatusCode::INTERNAL_SERVER_ERROR.into_response())
                }
            }
            _ => {
                log::warn!("error while processing input json: {e}");
                Err(StatusCode::INTERNAL_SERVER_ERROR.into_response())
            }
        },
    };

    (result, data_usage)
}

pub struct ValidatedInfo {
    freeze_id: u64,
    model: String,
    prompt_token_estimate: i32,
}

impl ValidatedInfo {
    pub async fn unfreeze_and_deduct(self, app: &AppState, usage: CompletionUsage) -> bool {
        app.unfreeze_and_deduct(
            self.model,
            self.freeze_id,
            Some(usage),
            self.prompt_token_estimate,
        )
        .await
    }

    /// use token estimation for deduction.
    pub async fn estimate(self, app: &AppState) -> bool {
        app.unfreeze_and_deduct(self.model, self.freeze_id, None, self.prompt_token_estimate)
            .await
    }

    /// do not deduct user credit
    pub async fn do_not_deduct(self, app: &AppState) -> bool {
        app.unfreeze_and_deduct(
            self.model,
            self.freeze_id,
            Some(CompletionUsage {
                prompt_tokens: 0,
                completion_tokens: 0,
                total_tokens: 0,
            }),
            self.prompt_token_estimate,
        )
        .await
    }
}

async fn validate_premission(
    app: &AppState,
    bearer: &str,
    context: ChatCompletionContext,
) -> Result<ValidatedInfo, Response> {
    // validate parsed context and check balance
    let Some(model) = context.model else {
        let rsp = (
            StatusCode::BAD_REQUEST,
            invalid_json_error("`model` not provided"),
        );
        return Err(rsp.into_response());
    };

    let Ok(token_counter) = get_token_counter(&model) else {
        return Err((StatusCode::NOT_FOUND, INVALID_MODEL_NAME.as_str()).into_response());
    };

    // This runs in blocking threadpool.
    let prompt_token_estimate = match token_counter.count_token(&context.token_count_info).await {
        Ok(count) => count,
        Err(cause) => {
            let rsp = (StatusCode::BAD_REQUEST, model_unsupported(cause));
            return Err(rsp.into_response());
        }
    };

    let freeze_id = match app
        .check_and_freeze_quota(&model, bearer, prompt_token_estimate)
        .await
    {
        CheckQuota::Ok(chat_id) => chat_id,
        CheckQuota::InvalidApiKey => {
            let rsp = (StatusCode::UNAUTHORIZED, INVALID_API_KEY_ERR.as_str());
            return Err(rsp.into_response());
        }
        CheckQuota::RateLimit => {
            let rsp = (StatusCode::TOO_MANY_REQUESTS, RATE_LIMIT_ERR.as_str());
            return Err(rsp.into_response());
        }
        CheckQuota::InsufficentBalance => {
            let rsp = (StatusCode::TOO_MANY_REQUESTS, INSUFFICIENT_QUOTA.as_str());
            return Err(rsp.into_response());
        }
        CheckQuota::InternalError => {
            return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
        }
    };
    log::info!("new chat request FreezeId={}", freeze_id);
    Ok(ValidatedInfo {
        freeze_id,
        model,
        prompt_token_estimate,
    })
}
