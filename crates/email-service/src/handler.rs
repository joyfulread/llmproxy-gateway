use std::sync::{Arc, Mutex};

use axum::{
    extract::State,
    response::{IntoResponse, Response},
    Json,
};
use email_service::Mail;
use hyper::StatusCode;
use lettre::{message::header::ContentType, AsyncTransport as _, Message};

use crate::TokioMailer;

// handlers

pub async fn send_email(
    State(mailer): State<Arc<Mutex<TokioMailer>>>,
    Json(mail): Json<Mail>,
) -> Result<Response, Response> {
    let message = build_message(mail)?;
    let mailer = mailer.lock().unwrap().clone();
    if let Err(e) = mailer.send(message).await {
        let error_message = format!("error sending mail message {e}");
        log::error!("{}", error_message);
        return Err((StatusCode::INTERNAL_SERVER_ERROR, error_message).into_response());
    }
    Ok(StatusCode::OK.into_response())
}

// utils

fn build_message(mail: Mail) -> Result<Message, Response> {
    Message::builder()
        .from(mail.from)
        .to(mail.to)
        .header(ContentType::TEXT_HTML)
        .subject(mail.subject.clone())
        .body(mail.body)
        .map_err(|e| {
            let error_message = format!("error building mail message {e}");
            log::error!("{}", error_message);
            (StatusCode::UNPROCESSABLE_ENTITY, error_message).into_response()
        })
}
