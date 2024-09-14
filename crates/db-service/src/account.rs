use axum::{
    http::StatusCode,
    response::{IntoResponse as _, Response},
};
use entity::{account, prelude::Account};
use sea_orm::{prelude::*, ExecResult, Set, Statement, UpdateResult};

pub const INITIAL_API_KEY_LIMIT: u8 = 5;

pub async fn create_account_txn<C: ConnectionTrait>(
    txn: &C,
    user_id: u64,
) -> Result<account::Model, DbErr> {
    let model = account::ActiveModel {
        user_id: Set(user_id as i32),
        ..Default::default()
    };
    model.insert(txn).await
}

async fn add_credit_txn<C: ConnectionTrait>(
    txn: &C,
    user_id: u64,
    amount: Decimal,
) -> Result<UpdateResult, DbErr> {
    Account::update_many()
        .col_expr(
            account::Column::Credit,
            Expr::col(account::Column::Credit).add(amount),
        )
        .col_expr(
            account::Column::AccumulatedTopup,
            Expr::col(account::Column::AccumulatedTopup).add(amount),
        )
        .filter(account::Column::UserId.eq(user_id as i32))
        .exec(txn)
        .await
}

pub async fn deduct_credit_txn<C: ConnectionTrait>(
    txn: &C,
    user_id: u64,
    amount: Decimal,
) -> Result<ExecResult, DbErr> {
    let stmt = Statement::from_sql_and_values(
        txn.get_database_backend(),
        r#"CALL balance_deduct_credit(?, ?)"#,
        [(user_id as i32).into(), amount.into()],
    );

    let result = txn.execute(stmt).await?;
    Ok(result)
}

pub fn handle_add_credit_result(res: Result<UpdateResult, DbErr>) -> Result<(), Response> {
    match res {
        Ok(UpdateResult { rows_affected }) => {
            if rows_affected == 0 {
                return Err((StatusCode::NOT_FOUND, "user not found").into_response());
            } else {
                return Ok(());
            }
        }
        Err(e) => {
            log::error!("error adding credit: {e}");
            return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response());
        }
    }
}

pub fn handle_deduct_credit_error(e: DbErr) -> Response {
    if let DbErr::Exec(RuntimeErr::SqlxError(SqlxError::Database(ref db_err))) = e {
        // exceed api key limit.
        if db_err.code().is_some_and(|code| code == "45000") {
            return (StatusCode::PAYMENT_REQUIRED, db_err.message().to_string()).into_response();
        }
    }
    log::error!("error deducting credit: {e}");
    return (StatusCode::INTERNAL_SERVER_ERROR, "failed to deduct credit").into_response();
}
