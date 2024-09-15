use axum::response::Response;
use axum::{extract::State, Json};
use sea_orm::sqlx::types::Decimal;
use sea_orm::{prelude::*, Statement};
use serde::Deserialize;

use crate::account::refund_credit_txn;
use crate::utils::handle_sql_error;
use crate::{begin_txn, commit_txn};

use super::ApiKeyId;

#[derive(Deserialize)]
pub struct DeleteApiKey {
    user_id: u64,
    api_key_id: ApiKeyId,
}

/// Delete api key and return fund to main account.
pub async fn delete_api_key(
    State(db): State<DatabaseConnection>,
    Json(delete): Json<DeleteApiKey>,
) -> Response {
    let txn = begin_txn!(db);

    let credit = match delete_api_key_txn(&txn, &delete.api_key_id, delete.user_id).await {
        Err(ref e) => {
            return handle_sql_error(e, StatusCode::BAD_REQUEST);
        }
        Ok(credit) => credit,
    };

    // this is the sub api
    if let Some(credit) = credit {
        if let Err(e) = refund_credit_txn(&txn, delete.user_id, credit).await {
            log::error!("Failed to refund credit on api deletion: {:?}", e);
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }

        // TODO: record this somewhere in some transaction table
    }

    commit_txn!(txn);

    StatusCode::OK.into_response()
}

const DELETE_API_SQL: &str = r#"
SET @credit = NULL;

CALL delete_api_key(?, ?, @credit);

SELECT @credit;
"#;

async fn delete_api_key_txn<C: ConnectionTrait>(
    txn: &C,
    api_key_id: &ApiKeyId,
    user_id: u64,
) -> Result<Option<Decimal>, DbErr> {
    let statement = Statement::from_sql_and_values(
        sea_orm::DatabaseBackend::MySql,
        DELETE_API_SQL,
        [api_key_id.as_ref().into(), (user_id as i32).into()],
    );

    let Some(result) = txn.query_one(statement).await? else {
        return Ok(None);
    };
    let result = result.try_get_by_index::<Decimal>(0)?;
    Ok(Some(result))
}
