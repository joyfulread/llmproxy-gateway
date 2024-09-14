#[macro_export]
macro_rules! begin_txn {
    ($db:expr) => {{
        use axum::http::StatusCode;
        use axum::response::IntoResponse;
        use sea_orm::TransactionTrait;
        match $db.begin().await {
            Ok(tx) => tx,
            Err(e) => {
                log::error!("error starting transaction: {e}");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        }
    }};
}

#[macro_export]
macro_rules! commit_txn {
    ($txn:expr) => {
        use axum::http::StatusCode;
        use axum::response::IntoResponse;
        if let Err(e) = $txn.commit().await {
            log::error!("error committing transaction: {e}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
}
