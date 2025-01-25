use axum::{extract::State, response::Response, Json};
use chrono::NaiveDate;
use endpoints::DB_GET_DAILY_USAGE;
use h2c_client::utils::AxumHttpClient as _;
use hyper::Method;
use serde::{Deserialize, Serialize};

use crate::{auth_middleware::UserId, AppState};

// queries

#[derive(Deserialize)]
pub struct DailyUsageQuery {
    start_date_inclusive: NaiveDate,
    end_date_inclusive: NaiveDate,
}

// db-queries

#[derive(Serialize)]
pub struct DailyUsageQueryDB<'a> {
    user_id: u32,
    start_date_inclusive: &'a NaiveDate,
    end_date_inclusive: &'a NaiveDate,
}

// handlers

pub async fn get_daily_usage(
    State(app): State<AppState>,
    UserId(user_id): UserId,
    Json(query): Json<DailyUsageQuery>,
) -> Response {
    app.db_client
        .request_json(
            Method::GET,
            &DB_GET_DAILY_USAGE,
            &DailyUsageQueryDB {
                user_id,
                start_date_inclusive: &query.start_date_inclusive,
                end_date_inclusive: &query.end_date_inclusive,
            },
        )
        .await
}
