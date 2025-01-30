use axum::{
    body::Bytes,
    http::StatusCode,
    response::{IntoResponse as _, Response},
};
use sea_orm::{
    DatabaseConnection, DatabaseTransaction, DbErr, RuntimeErr, SqlxError, TransactionTrait as _,
};

use crate::apikey::ApiKeyId;

pub async fn begin_txn(db: &DatabaseConnection) -> Result<DatabaseTransaction, Response> {
    db.begin().await.map_err(|e| {
        log::error!("error starting transaction: {e}");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    })
}

pub async fn commit_txn(txn: DatabaseTransaction) -> Result<(), Response> {
    txn.commit().await.map_err(|e| {
        log::error!("error committing transaction: {e}");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    })
}

pub fn get_user_id_from_bytes(user_id: Bytes) -> Result<u32, Response> {
    let user_id_be_bytes: Result<[u8; 4], _> = user_id.as_ref().try_into();
    match user_id_be_bytes {
        Ok(be) => Ok(u32::from_be_bytes(be)),
        Err(e) => {
            log::error!("error reading user_id: {}", e);
            Err(StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
    }
}

pub fn get_api_key_id_from_bytes(user_id: Bytes) -> Result<ApiKeyId, Response> {
    let api_key_id: Result<ApiKeyId, _> = user_id.as_ref().try_into();
    match api_key_id {
        Ok(api_key_id) => Ok(api_key_id),
        Err(e) => {
            log::error!("error reading api_key_id: {}", e);
            Err(StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
    }
}

pub fn handle_sql_error(e: &DbErr, custom_code: StatusCode) -> Response {
    match e {
        DbErr::Exec(RuntimeErr::SqlxError(SqlxError::Database(db_err))) => {
            if db_err.code().is_some_and(|code| code == "45000") {
                (custom_code, db_err.message().to_string()).into_response()
            } else {
                log::error!("SQLX error request DB: {e}");
                (StatusCode::INTERNAL_SERVER_ERROR, "DB request error").into_response()
            }
        }
        DbErr::RecordNotFound(msg) => {
            log::error!("error not found DB: {msg}");
            StatusCode::NOT_FOUND.into_response()
        }
        _ => {
            log::error!("error request DB: {e}");
            (StatusCode::INTERNAL_SERVER_ERROR, "DB request error").into_response()
        }
    }
}
