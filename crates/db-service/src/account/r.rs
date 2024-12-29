use axum::{
    body::Bytes,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use entity::{
    account,
    prelude::{Account, User},
    user,
};
use sea_orm::{prelude::*, FromQueryResult, QuerySelect};
use serde::Serialize;

use crate::utils::get_user_id_from_bytes;

#[derive(Serialize)]
pub struct GetAccountResponse {
    pub email: String,
    pub created_at: DateTimeUtc,
    pub updated_at: DateTimeUtc,
    pub credit: Decimal,
    pub total_credit: Decimal,
    pub accumulated_topup: Decimal,
    pub api_key_limit: u8,
}

#[derive(FromQueryResult)]
struct GetUser {
    pub email: String,
}

#[derive(FromQueryResult)]
struct GetAccount {
    pub created_at: DateTimeUtc,
    pub updated_at: DateTimeUtc,
    pub credit: Decimal,
    pub total_credit: Decimal,
    pub accumulated_topup: Decimal,
    pub api_key_limit: u8,
}

pub async fn get_account(State(db): State<DatabaseConnection>, user_id: Bytes) -> Response {
    let user_id = match get_user_id_from_bytes(user_id) {
        Err(rsp) => return rsp,
        Ok(user_id) => user_id,
    };
    match get_account_txn(&db, user_id).await {
        Ok(Some(info)) => (StatusCode::OK, Json(info)).into_response(),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => {
            log::error!("error getting account info: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

pub async fn get_account_txn<C: ConnectionTrait>(
    txn: &C,
    user_id: u32,
) -> Result<Option<GetAccountResponse>, DbErr> {
    let result = User::find()
        .filter(account::Column::UserId.eq(user_id as i32))
        .select_only()
        .column(user::Column::Email)
        .find_also_related(Account)
        .select_only()
        .columns([
            account::Column::CreatedAt,
            account::Column::UpdatedAt,
            account::Column::Credit,
            account::Column::TotalCredit,
            account::Column::AccumulatedTopup,
            account::Column::ApiKeyLimit,
        ])
        .into_model::<GetUser, GetAccount>()
        .one(txn)
        .await?;
    if let Some((user, Some(account))) = result {
        Ok(Some(GetAccountResponse {
            email: user.email,
            created_at: account.created_at,
            updated_at: account.updated_at,
            credit: account.credit,
            total_credit: account.total_credit,
            accumulated_topup: account.accumulated_topup,
            api_key_limit: account.api_key_limit,
        }))
    } else {
        Ok(None)
    }
}

pub async fn get_accumulated_topup(
    State(db): State<DatabaseConnection>,
    user_id: Bytes,
) -> Response {
    let user_id = match get_user_id_from_bytes(user_id) {
        Err(rsp) => return rsp,
        Ok(user_id) => user_id,
    };
    match get_accumulated_topup_txn(&db, user_id as i32).await {
        Ok(Some(acc_topup)) => (StatusCode::OK, Json(acc_topup)).into_response(),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => {
            log::error!("error getting accumulaterd topup: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

pub(crate) async fn get_accumulated_topup_txn<C: ConnectionTrait>(
    txn: &C,
    user_id: i32,
) -> Result<Option<Decimal>, DbErr> {
    Account::find()
        .filter(account::Column::UserId.eq(user_id))
        .select_only()
        .column(account::Column::AccumulatedTopup)
        .into_tuple()
        .one(txn)
        .await
}
