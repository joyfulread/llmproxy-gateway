use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use entity::{prelude::User, user};
use rand::Rng as _;
use sea_orm::{prelude::*, QuerySelect as _, Set};
use serde::Deserialize;

use crate::{account::create_account_txn, begin_txn, commit_txn};

#[derive(Deserialize)]
pub struct AccountBodyOwned {
    pub email: String,
    pub password: String,
}

/// GET /email
pub async fn check_email_exist(
    State(db): State<DatabaseConnection>,
    email: String,
) -> impl IntoResponse {
    let any = User::find()
        .select_only()
        .column(user::Column::Id)
        .filter(user::Column::Email.eq(email))
        .count(&db)
        .await;
    match any {
        Ok(0) => StatusCode::NOT_FOUND,
        Ok(_) => StatusCode::OK,
        Err(e) => {
            log::error!("error checking email exist: {e}");
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}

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

    (StatusCode::CREATED, (new_user.id as u64).to_be_bytes()).into_response()
}

/// GET /user, returns user_id
pub async fn check_user(
    State(db): State<DatabaseConnection>,
    Json(account): Json<AccountBodyOwned>,
) -> Response {
    let id_password: Result<Option<(i32, String)>, _> = User::find()
        .filter(user::Column::Email.eq(account.email))
        .select_only()
        .column(user::Column::Id)
        .column(user::Column::PasswardSha)
        .into_tuple()
        .one(&db)
        .await;
    let (id, password_sha) = match id_password {
        Ok(Some((id, passward_sha))) => (id as u64, passward_sha),
        Ok(None) => return StatusCode::UNAUTHORIZED.into_response(),
        Err(e) => {
            log::error!("error checking user: {e}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    match bcrypt::verify(account.password, &password_sha) {
        Ok(true) => (StatusCode::OK, id.to_be_bytes()).into_response(),
        Ok(false) => StatusCode::UNAUTHORIZED.into_response(),
        Err(e) => {
            log::error!("error verifying password: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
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
