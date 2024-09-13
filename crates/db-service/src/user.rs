use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use entity::user::{self, Entity as User};
use sea_orm::{prelude::*, QuerySelect, Set};
use serde::Deserialize;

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
    let password_sha = match bcrypt::hash(account.password, bcrypt::DEFAULT_COST) {
        Ok(sha) => sha,
        Err(e) => {
            log::error!("error computing password hash: {e}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let new_user = user::ActiveModel {
        email: Set(account.email),
        passward_sha: Set(password_sha),
        ..Default::default()
    };
    let user_id = match new_user.insert(&db).await {
        Ok(new_user) => new_user.id as u64,
        Err(e) => {
            if let DbErr::Exec(RuntimeErr::SqlxError(SqlxError::Database(ref db_err))) = e {
                if db_err.code().is_some_and(|code| code == "23000") {
                    return (StatusCode::UNPROCESSABLE_ENTITY, "account exists").into_response();
                }
            }
            log::error!("error inserting new user: {e}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    (StatusCode::CREATED, user_id.to_be_bytes()).into_response()
}

/// GET /user, returns user_id
pub async fn check_user(
    State(db): State<DatabaseConnection>,
    Json(account): Json<AccountBodyOwned>,
) -> Response {
    let result: Result<Option<(i32, String)>, _> = User::find()
        .filter(user::Column::Email.eq(account.email))
        .select_only()
        .column(user::Column::Id)
        .column(user::Column::PasswardSha)
        .into_tuple()
        .one(&db)
        .await;
    let (id, password_sha) = match result {
        Ok(Some((id, passward_sha))) => (id as u64, passward_sha),
        Ok(None) => return StatusCode::UNAUTHORIZED.into_response(),
        Err(e) => {
            log::error!("error checking user: {e}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let verify_result = bcrypt::verify(account.password, &password_sha);
    match verify_result {
        Ok(true) => (StatusCode::OK, id.to_be_bytes()).into_response(),
        Ok(false) => StatusCode::UNAUTHORIZED.into_response(),
        Err(e) => {
            log::error!("error verifying password: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}
