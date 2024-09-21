use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use chrono::{Days, Local, NaiveDate};
use entity::{prelude::Transactions, transactions};
use sea_orm::{prelude::*, FromQueryResult, QueryOrder, QuerySelect};
use serde::{Deserialize, Serialize};

use crate::apikey::ApiKeyId;

#[derive(Deserialize)]
pub struct ListTransactionByUserId {
    user_id: u32,
    is_sub_key: Option<bool>,
    date: Option<NaiveDate>,
    id_less_than: Option<u64>,
    limit: u64,
}

pub async fn get_transactions_by_user_id(
    State(db): State<DatabaseConnection>,
    Json(query): Json<ListTransactionByUserId>,
) -> Response {
    let date = query
        .date
        .unwrap_or_else(|| Local::now().naive_local().date());
    match find_transactions_by_user_id_txn(
        &db,
        query.user_id,
        query.is_sub_key,
        date,
        query.id_less_than,
        query.limit,
    )
    .await
    {
        Ok(tx) => (StatusCode::OK, Json(tx)).into_response(),
        Err(e) => {
            log::error!("error listing transactions: {}", e);
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

#[derive(Deserialize)]
pub struct ListTransactionByApiKeyId {
    api_key_id: ApiKeyId,
    date: Option<NaiveDate>,
    id_less_than: Option<u64>,
    limit: u64,
}

pub async fn get_transactions_by_api_key(
    State(db): State<DatabaseConnection>,
    Json(query): Json<ListTransactionByApiKeyId>,
) -> Response {
    let date = query
        .date
        .unwrap_or_else(|| Local::now().naive_local().date());
    match find_transactions_by_api_key_txn(
        &db,
        &query.api_key_id,
        date,
        query.id_less_than,
        query.limit,
    )
    .await
    {
        Ok(tx) => (StatusCode::OK, Json(tx)).into_response(),
        Err(e) => {
            log::error!("error listing transactions: {}", e);
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

const MAX_LIMIT: u64 = 128;
const TRNASCTION_COLS: [transactions::Column; 9] = [
    transactions::Column::Id,
    transactions::Column::DateTime,
    transactions::Column::IsSubKey,
    transactions::Column::Model,
    transactions::Column::PromptTokens,
    transactions::Column::CompletionTokens,
    transactions::Column::DataUsage,
    transactions::Column::TokenCost,
    transactions::Column::DataCost,
];

#[derive(FromQueryResult, Serialize)]
pub struct TransactionInfo {
    pub id: u64,
    pub date_time: DateTime,
    pub is_sub_key: i8,
    pub model: String,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub data_usage: u32,
    pub token_cost: Decimal,
    pub data_cost: Decimal,
}

pub(crate) async fn find_transactions_by_user_id_txn<C: ConnectionTrait>(
    txn: &C,
    user_id: u32,
    is_sub_key: Option<bool>,
    date: NaiveDate,
    id_less_than: Option<u64>,
    limit: u64,
) -> Result<Vec<TransactionInfo>, DbErr> {
    let next_day = date + Days::new(1);
    let mut query_filter = Transactions::find()
        .select_only()
        .columns(TRNASCTION_COLS)
        .filter(transactions::Column::UserId.eq(user_id as i32));

    if let Some(is_sub_key) = is_sub_key {
        query_filter = query_filter.filter(transactions::Column::IsSubKey.eq(is_sub_key));
    }

    query_filter = query_filter.filter(
        transactions::Column::DateTime
            .gte(date)
            .and(transactions::Column::DateTime.lt(next_day)),
    );

    if let Some(id_less_than) = id_less_than {
        query_filter = query_filter.filter(transactions::Column::Id.lt(id_less_than));
    }

    query_filter
        .order_by_desc(transactions::Column::Id)
        .limit(limit.min(MAX_LIMIT))
        .into_model()
        .all(txn)
        .await
}

pub(crate) async fn find_transactions_by_api_key_txn<C: ConnectionTrait>(
    txn: &C,
    api_key_id: &ApiKeyId,
    date: NaiveDate,
    id_less_than: Option<u64>,
    limit: u64,
) -> Result<Vec<TransactionInfo>, DbErr> {
    let next_day = date + Days::new(1);
    let mut query_filter = Transactions::find()
        .select_only()
        .columns(TRNASCTION_COLS)
        .filter(transactions::Column::ApiKeyId.eq(api_key_id.as_ref()))
        .filter(
            transactions::Column::DateTime
                .gte(date)
                .and(transactions::Column::DateTime.lt(next_day)),
        );

    if let Some(id_less_than) = id_less_than {
        query_filter = query_filter.filter(transactions::Column::Id.lt(id_less_than));
    }

    query_filter
        .order_by_desc(transactions::Column::Id)
        .limit(limit.min(MAX_LIMIT))
        .into_model()
        .all(txn)
        .await
}
