use axum::extract::{Json, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse as _, Response};
use sea_orm::{prelude::*, ExecResult, Statement};
use serde::Deserialize;

use crate::account::{deduct_credit_txn, handle_deduct_credit_error};
use crate::{begin_txn, commit_txn};

use super::ApiKeyId;

#[derive(Deserialize)]
pub struct TopupSubApiKey {
    user_id: u64,
    api_key_id: ApiKeyId,
    amount: Decimal,
}

pub async fn topup_sub_api_key(
    State(db): State<DatabaseConnection>,
    Json(topup): Json<TopupSubApiKey>,
) -> Response {
    let txn = begin_txn!(db);

    if let Err(e) = deduct_credit_txn(&txn, topup.user_id, topup.amount).await {
        return handle_deduct_credit_error(e);
    }

    if let Err(e) = topup_sub_api_key_txn(&txn, topup.api_key_id, topup.amount).await {
        return handle_topup_sub_api_key_error(e);
    }

    commit_txn!(txn);

    StatusCode::OK.into_response()
}

async fn topup_sub_api_key_txn<C: ConnectionTrait>(
    txn: &C,
    api_key_id: ApiKeyId,
    amount: Decimal,
) -> Result<ExecResult, DbErr> {
    let stmt = Statement::from_sql_and_values(
        txn.get_database_backend(),
        r#"CALL topup_sub_api_key(?, ?)"#,
        [api_key_id.as_ref().into(), amount.into()],
    );
    txn.execute(stmt).await
}

fn handle_topup_sub_api_key_error(e: DbErr) -> Response {
    if let DbErr::Exec(RuntimeErr::SqlxError(SqlxError::Database(ref db_err))) = e {
        if db_err.code().is_some_and(|code| code == "45000") {
            return (StatusCode::BAD_REQUEST, db_err.message().to_string()).into_response();
        }
    }
    log::error!("error creating new api key: {e}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "failed to create api key",
    )
        .into_response()
}
