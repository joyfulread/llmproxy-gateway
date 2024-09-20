use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use entity::user;
use rand::Rng as _;
use sea_orm::{prelude::*, Set};

use crate::{account::create_account_txn, begin_txn, commit_txn};

use super::AccountBodyOwned;

/// POST /user, returns user_id
pub async fn create_user(
    State(db): State<DatabaseConnection>,
    Json(account): Json<AccountBodyOwned>,
) -> Response {
    let password_sha = match bcrypt_password(&account.password) {
        Ok(sha) => sha,
        Err(e) => {
            log::error!("error computing password hash: {e}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    let txn = begin_txn!(db);

    let new_user = match create_user_txn(&txn, account.email, password_sha).await {
        Ok(new_user) => new_user,
        Err(e) => return handle_create_user_err(e),
    };

    if let Err(e) = create_account_txn(&txn, new_user.id as u32).await {
        log::error!("error creating account: {e}");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    commit_txn!(txn);

    (StatusCode::CREATED, (new_user.id as u32).to_be_bytes()).into_response()
}

async fn create_user_txn<C: ConnectionTrait>(
    txn: &C,
    email: String,
    password_sha: String,
) -> Result<user::Model, DbErr> {
    let new_user = user::ActiveModel {
        email: Set(email),
        passward_sha: Set(password_sha),
        ..Default::default()
    };
    new_user.insert(txn).await
}

fn handle_create_user_err(err: DbErr) -> Response {
    if let DbErr::Exec(RuntimeErr::SqlxError(SqlxError::Database(ref db_err))) = err {
        if db_err.code().is_some_and(|code| code == "23000") {
            return (StatusCode::UNPROCESSABLE_ENTITY, "account exists").into_response();
        }
    }
    log::error!("error inserting new user: {err}");
    StatusCode::INTERNAL_SERVER_ERROR.into_response()
}

fn bcrypt_password(password: &str) -> bcrypt::BcryptResult<String> {
    let mut salt = [0u8; 16];
    rand::thread_rng().fill(&mut salt);
    bcrypt::hash_with_salt(password, bcrypt::DEFAULT_COST, salt)
        .map(|r| r.format_for_version(bcrypt::Version::TwoB))
}
