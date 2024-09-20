use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use entity::{prelude::User, user};
use sea_orm::{prelude::*, QuerySelect as _};

use super::AccountBodyOwned;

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
        Ok(Some((id, passward_sha))) => (id as u32, passward_sha),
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
