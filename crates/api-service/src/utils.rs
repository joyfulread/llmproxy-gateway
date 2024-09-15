use axum::{
    body::Bytes,
    http::HeaderValue,
    response::{IntoResponse, Response},
};
use hyper::{header::CONTENT_TYPE, Method, Request, StatusCode, Uri};
use serde::Serialize;

use crate::AppState;

pub async fn make_db_request_json<S: Serialize>(
    app: &AppState,
    method: Method,
    endpoint: &Uri,
    data: &S,
) -> Response {
    let Ok(body) = serde_json::to_string(data) else {
        log::error!("error serializing json");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Ok(req) = Request::builder()
        .uri(endpoint)
        .method(method)
        .header(
            CONTENT_TYPE,
            HeaderValue::from_static(mime::APPLICATION_JSON.as_ref()),
        )
        .body(body.into())
    else {
        log::error!("error building request");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let rsp = match app.db_client.request(req).await {
        Ok(rsp) => rsp,
        Err(e) => {
            log::error!("error making request {}", e);
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    rsp.into_response()
}

pub async fn make_db_request_bytes(
    app: &AppState,
    method: Method,
    endpoint: &Uri,
    data: Bytes,
) -> Response {
    let Ok(req) = Request::builder()
        .uri(endpoint)
        .method(method)
        .body(data.into())
    else {
        log::error!("error building request");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let rsp = match app.db_client.request(req).await {
        Ok(rsp) => rsp,
        Err(e) => {
            log::error!("error making request {}", e);
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    rsp.into_response()
}
