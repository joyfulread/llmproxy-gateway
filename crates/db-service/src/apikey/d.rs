use auth::api_key::is_sub_key;
use axum::http::StatusCode;
use axum::response::{IntoResponse as _, Response};
use axum::{extract::State, Json};
use chrono::{Duration, Utc};
use entity::{api_key, prelude::ApiKey};
use sea_orm::sqlx::types::Decimal;
use sea_orm::{prelude::*, QuerySelect};
use serde::Deserialize;

use crate::account::add_to_account_credits_txn;
use crate::utils::{begin_txn, commit_txn, handle_sql_error};

use super::ApiKeyId;

#[derive(Deserialize)]
pub struct DeleteApiKey {
    user_id: u32,
    api_key_id: ApiKeyId,
    delete_apikey_cooldown: Option<std::time::Duration>,
}

/// Delete api key and return fund to main account.
pub async fn delete_api_key(
    State(db): State<DatabaseConnection>,
    Json(delete): Json<DeleteApiKey>,
) -> Result<Response, Response> {
    let txn = begin_txn(&db).await?;

    let credit = delete_api_key_txn(&txn, &delete).await.map_err(|ref e| {
        log::error!("error deleting api key {e}");
        handle_sql_error(e, StatusCode::BAD_REQUEST)
    })?;

    add_to_account_credits_txn(
        &txn,
        delete.user_id,
        credit.unwrap_or_default(),
        Decimal::ZERO,
    )
    .await
    .map_err(|ref e| {
        log::error!("Failed to refund credit on api deletion: {e}");
        handle_sql_error(e, StatusCode::INTERNAL_SERVER_ERROR)
    })?;

    commit_txn(txn).await?;

    Ok(StatusCode::OK.into_response())
}

async fn delete_api_key_txn<C: ConnectionTrait>(
    txn: &C,
    delete: &DeleteApiKey,
) -> Result<Option<Decimal>, DbErr> {
    let mut credit = None;

    if is_sub_key(&delete.api_key_id) {
        let (credit_opt, sub_key_last_used) = get_sub_api_key_info(txn, delete).await?;
        check_delete_apikey_cooldown(sub_key_last_used, delete)?;
        credit = credit_opt;
    }

    let delete_result = ApiKey::delete_many()
        .filter(api_key::Column::Id.eq(delete.api_key_id.as_ref()))
        .exec(txn)
        .await?;

    if delete_result.rows_affected == 0 {
        return Err(DbErr::RecordNotFound("api key not found".into()));
    }

    Ok(credit)
}

async fn get_sub_api_key_info<C: ConnectionTrait>(
    txn: &C,
    delete: &DeleteApiKey,
) -> Result<(Option<Decimal>, Option<DateTimeUtc>), DbErr> {
    let Some((credit, sub_key_last_used)) = ApiKey::find()
        .filter(api_key::Column::Id.eq(delete.api_key_id.as_ref()))
        .select_only()
        .column(api_key::Column::Credit)
        .column(api_key::Column::SubKeyLastUsed)
        .into_tuple::<(Option<Decimal>, Option<DateTimeUtc>)>()
        .one(txn)
        .await?
    else {
        return Err(DbErr::RecordNotFound("Apikey does not exist".into()));
    };

    Ok((credit, sub_key_last_used))
}

fn check_delete_apikey_cooldown(
    sub_key_last_used: Option<DateTimeUtc>,
    delete: &DeleteApiKey,
) -> Result<(), DbErr> {
    let delete_apikey_cooldown = delete
        .delete_apikey_cooldown
        .and_then(|d| Duration::from_std(d).ok())
        .unwrap_or_default();

    if sub_key_last_used.is_some_and(|t| t + delete_apikey_cooldown > Utc::now()) {
        return Err(DbErr::Custom(format!(
            "Cannot delete api key within {} hours of last usage",
            delete_apikey_cooldown.num_hours()
        )));
    }

    Ok(())
}
