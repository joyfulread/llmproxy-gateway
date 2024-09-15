use axum::{
    body::Bytes,
    http::StatusCode,
    response::{IntoResponse as _, Response},
};
use sea_orm::{DbErr, RuntimeErr, SqlxError};

pub fn get_user_id_from_bytes(user_id: Bytes) -> Result<u64, Response> {
    let user_id_be_bytes: Result<[u8; 8], _> = user_id.as_ref().try_into();
    match user_id_be_bytes {
        Ok(be) => Ok(u64::from_be_bytes(be)),
        Err(e) => {
            log::error!("error reading user_id: {}", e);
            Err(StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
    }
}

pub fn handle_sql_error(e: &DbErr, custom_code: StatusCode) -> Response {
    if let DbErr::Exec(RuntimeErr::SqlxError(SqlxError::Database(db_err))) = e {
        if db_err.code().is_some_and(|code| code == "45000") {
            return (custom_code, db_err.message().to_string()).into_response();
        }
    }
    log::error!("error request DB: {e}");
    (StatusCode::INTERNAL_SERVER_ERROR, "DB request error").into_response()
}
