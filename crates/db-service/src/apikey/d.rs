use axum::response::Response;
use axum::{extract::State, Json};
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

/// Delete api key and return fund to main account.
pub async fn delete_api_key(
    State(db): State<DatabaseConnection>,
    Json(delete): Json<DeleteApiKey>,
) -> Response {
    let txn = begin_txn!(db);

    let credit = match delete_api_key_txn(&txn, &delete.api_key_id).await {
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
) -> Result<Option<Decimal>, DbErr> {
    let credit = ApiKey::find()
        .filter(api_key::Column::Id.eq(api_key_id.as_ref()))
        .select_only()
        .column(api_key::Column::Credit)
        .into_tuple::<Option<Decimal>>()
        .one(txn)
        .await?;

    let Some(credit) = credit else {
        return Err(DbErr::Custom("Apikey does not exist".into()));
    };

    ApiKey::delete_many()
        .filter(api_key::Column::Id.eq(api_key_id.as_ref()))
        .exec(txn)
        .await?;

    Ok(credit)
}
