use axum::extract::{Json, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use entity::api_key;
use entity::prelude::ApiKey;
use sea_orm::{prelude::*, ExecResult, Statement, UpdateResult};
use serde::Deserialize;

use crate::account::deduct_credit_fail_if_insufficient_txn;
use crate::utils::{begin_txn, commit_txn, handle_sql_error};

use super::ApiKeyId;

/*
ADD: adjust only credit and NOT accumulated_topup.
Use negative amount for subtraction.
*/
pub(crate) async fn add_to_sub_api_key_txn<C: ConnectionTrait>(
    txn: &C,
    api_key_id: &ApiKeyId,
    amount: Decimal,
) -> Result<ExecResult, DbErr> {
    let stmt = Statement::from_sql_and_values(
        txn.get_database_backend(),
        r#"CALL add_to_sub_api_key(?, ?)"#,
        [api_key_id.as_ref().into(), amount.into()],
    );
    txn.execute(stmt).await
}

/*
TOPUP: increment both credit and accumulated_topup
*/

#[derive(Deserialize)]
pub struct TopupSubApiKey {
    user_id: u32,
    api_key_id: ApiKeyId,
    amount: Decimal,
}

pub async fn topup_sub_api_key(
    State(db): State<DatabaseConnection>,
    Json(topup): Json<TopupSubApiKey>,
) -> Result<Response, Response> {
    let txn = begin_txn(&db).await?;

    deduct_credit_fail_if_insufficient_txn(&txn, topup.user_id, topup.amount)
        .await
        .map_err(|ref e| {
            log::error!("failed to deduct account credit: {e}");
            handle_sql_error(e, StatusCode::PAYMENT_REQUIRED)
        })?;

    topup_sub_api_key_txn(&txn, &topup.api_key_id, topup.amount)
        .await
        .map_err(|ref e| {
            log::error!("failed to top up sub api key: {e}");
            handle_sql_error(e, StatusCode::BAD_REQUEST)
        })?;

    commit_txn(txn).await?;

    Ok(StatusCode::OK.into_response())
}

async fn topup_sub_api_key_txn<C: ConnectionTrait>(
    txn: &C,
    api_key_id: &ApiKeyId,
    amount: Decimal,
) -> Result<ExecResult, DbErr> {
    if amount.is_sign_negative() {
        return Err(DbErr::Custom("Cannot topup netgative amount".to_string()));
    }
    // custom error is thrown here if api key is not found or if the api key is a main key.
    let stmt = Statement::from_sql_and_values(
        txn.get_database_backend(),
        r#"CALL topup_sub_api_key(?, ?)"#,
        [api_key_id.as_ref().into(), amount.into()],
    );
    txn.execute(stmt).await
}

/*
UPDATE DETAILS
*/

#[derive(Deserialize)]
pub struct UpdateApiKeyDetails {
    id: ApiKeyId,
    model_black_white_list: Option<String>,
    tag: Option<String>,
}

pub async fn update_api_key_details(
    State(db): State<DatabaseConnection>,
    Json(update): Json<UpdateApiKeyDetails>,
) -> impl IntoResponse {
    match ApiKey::update_many()
        .filter(api_key::Column::Id.eq(update.id.as_ref()))
        .col_expr(api_key::Column::Tag, update.tag.into())
        .col_expr(
            api_key::Column::ModelBlackWhiteList,
            update.model_black_white_list.into(),
        )
        .col_expr(api_key::Column::UpdatedAt, Expr::current_timestamp().into())
        .exec(&db)
        .await
    {
        Ok(UpdateResult { rows_affected: 0 }) => StatusCode::NOT_FOUND,
        Ok(_) => StatusCode::OK,
        Err(e) => {
            log::error!("error response {}", e);
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}

/*
DEDUCT
*/

/// Throws 45000 if credit insufficient.
pub(crate) async fn deduct_sub_api_key_fail_if_insufficient_txn<C: ConnectionTrait>(
    txn: &C,
    id: ApiKeyId,
    amount: Decimal,
) -> Result<ExecResult, DbErr> {
    if amount.is_sign_negative() {
        return Err(DbErr::Custom("Cannot deduct negative amount".to_string()));
    }
    let stmt = Statement::from_sql_and_values(
        txn.get_database_backend(),
        r#"CALL deduct_sub_api_key(?, ?)"#,
        [id.as_ref().into(), amount.into()],
    );
    txn.execute(stmt).await
}
