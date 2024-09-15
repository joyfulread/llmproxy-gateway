use axum::extract::{Json, State};
use axum::response::Response;
use sea_orm::{prelude::*, ExecResult, Statement};
use serde::Deserialize;

use crate::account::deduct_credit_txn;
use crate::utils::handle_sql_error;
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

    if let Err(ref e) = deduct_credit_txn(&txn, topup.user_id, topup.amount).await {
        return handle_sql_error(e, StatusCode::PAYMENT_REQUIRED);
    }

    // TODO: record this in some consumption transaction.

    if let Err(ref e) =
        topup_sub_api_key_txn(&txn, &topup.api_key_id, topup.user_id, topup.amount).await
    {
        return handle_sql_error(e, StatusCode::BAD_REQUEST);
    }

    commit_txn!(txn);

    StatusCode::OK.into_response()
}

async fn topup_sub_api_key_txn<C: ConnectionTrait>(
    txn: &C,
    api_key_id: &ApiKeyId,
    user_id: u64,
    amount: Decimal,
) -> Result<ExecResult, DbErr> {
    let stmt = Statement::from_sql_and_values(
        txn.get_database_backend(),
        r#"CALL topup_sub_api_key(?, ?, ?)"#,
        [
            api_key_id.as_ref().into(),
            (user_id as i32).into(),
            amount.into(),
        ],
    );
    txn.execute(stmt).await
}
