use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use chrono::NaiveDate;
use entity::{prelude::UserDailyUsage, user_daily_usage};
use sea_orm::{prelude::*, FromQueryResult, QueryOrder, QuerySelect};
use serde::{Deserialize, Serialize};

use crate::utils::handle_sql_error;

const HARD_LIMIT: u64 = 128;

#[derive(Deserialize)]
pub struct DailyUsageQuery {
    user_id: u32,
    start_date_inclusive: NaiveDate,
    end_date_inclusive: NaiveDate,
}

#[derive(FromQueryResult, Serialize)]
pub struct DailyUsage {
    date: NaiveDate,
    data_cost: Decimal,
    token_cost: Decimal,
}

pub async fn get_daily_usage(
    State(db): State<DatabaseConnection>,
    Json(query): Json<DailyUsageQuery>,
) -> Result<Response, Response> {
    let daily_usage = get_user_daily_usage_txn(
        &db,
        query.user_id,
        query.start_date_inclusive,
        query.end_date_inclusive,
    )
    .await
    .map_err(|ref e| {
        log::error!("failed to get daily usage: {e}");
        handle_sql_error(e, StatusCode::INTERNAL_SERVER_ERROR)
    })?;
    Ok((StatusCode::OK, Json(daily_usage)).into_response())
}

async fn get_user_daily_usage_txn<C: ConnectionTrait>(
    txn: &C,
    user_id: u32,
    start_date_inclusive: NaiveDate,
    end_date_inclusive: NaiveDate,
) -> Result<Vec<DailyUsage>, DbErr> {
    UserDailyUsage::find()
        .select_only()
        .columns([
            user_daily_usage::Column::Date,
            user_daily_usage::Column::DataCost,
            user_daily_usage::Column::TokenCost,
        ])
        .filter(Expr::col(user_daily_usage::Column::UserId).eq(user_id as i32))
        .filter(
            Expr::col(user_daily_usage::Column::Date)
                .gte(start_date_inclusive)
                .and(Expr::col(user_daily_usage::Column::Date).lte(end_date_inclusive)),
        )
        .order_by_desc(user_daily_usage::Column::Date)
        .limit(HARD_LIMIT)
        .into_model()
        .all(txn)
        .await
}
