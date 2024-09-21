use axum::response::Response;
use axum::{extract::State, Json};
use chrono::{Duration, Utc};
use entity::{api_key, prelude::ApiKey};
use sea_orm::sqlx::types::Decimal;
use sea_orm::{prelude::*, QuerySelect};
use serde::Deserialize;

use crate::account::add_to_account_credits_txn;
use crate::{begin_txn, commit_txn};

use super::ApiKeyId;

#[derive(Deserialize)]
pub struct DeleteApiKey {
    user_id: u32,
    api_key_id: ApiKeyId,
}

const DELETE_TOPUP_COOLDOWN: Duration = Duration::hours(24);

/// Delete api key and return fund to main account.
pub async fn delete_api_key(
    State(db): State<DatabaseConnection>,
    Json(delete): Json<DeleteApiKey>,
) -> Response {
    let txn = begin_txn!(db);

    let credit = match delete_api_key_txn(&txn, &delete.api_key_id, DELETE_TOPUP_COOLDOWN).await {
        Err(ref e) => {
            return (StatusCode::BAD_REQUEST, e.to_string()).into_response();
        }
        Ok(credit) => credit,
    };

    if let Some(credit) = credit {
        // return the credit (or deficit) of apikey to main account
        if let Err(e) =
            add_to_account_credits_txn(&txn, delete.user_id, credit, Decimal::ZERO).await
        {
            log::error!("Failed to refund credit on api deletion: {:?}", e);
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    }

    commit_txn!(txn);

    StatusCode::OK.into_response()
}

async fn delete_api_key_txn<C: ConnectionTrait>(
    txn: &C,
    api_key_id: &ApiKeyId,
    topup_delete_cool_down: Duration,
) -> Result<Option<Decimal>, DbErr> {
    let find = ApiKey::find()
        .filter(api_key::Column::Id.eq(api_key_id.as_ref()))
        .select_only()
        .column(api_key::Column::Credit)
        .column(api_key::Column::LastTopupTime)
        .into_tuple::<(Option<Decimal>, Option<DateTimeUtc>)>()
        .one(txn)
        .await?;

    let Some((credit, last_top_up_time)) = find else {
        return Err(DbErr::Custom("Apikey does not exist".into()));
    };

    // We require some period after last topup before deleting the api key.
    if last_top_up_time.is_some_and(|t| t + topup_delete_cool_down < Utc::now()) {
        return Err(DbErr::Custom(format!(
            "Cannot delete api key within {} hours of last topup",
            topup_delete_cool_down.num_hours()
        )));
    }

    ApiKey::delete_many()
        .filter(api_key::Column::Id.eq(api_key_id.as_ref()))
        .exec(txn)
        .await?;

    Ok(credit)
}
