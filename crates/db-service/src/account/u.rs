//! The operations in this file are partial and cannot
//! be used without proper combination with others in a transaction.
use entity::{account, prelude::Account};
use sea_orm::{prelude::*, ExecResult, Statement, UpdateResult};

/*
ADD: adjust only credits and NOT accumulated_topup.
*/

/// Adjust both credit and total credit.
/// Use negative amount for subtraction.
/// Note that accumulated_topup is not affected.
pub(crate) async fn add_to_account_credits_txn<C: ConnectionTrait>(
    txn: &C,
    user_id: u32,
    amount_to_credit: Decimal,
    amount_to_total_credit: Decimal,
) -> Result<UpdateResult, DbErr> {
    Account::update_many()
        .col_expr(
            account::Column::Credit,
            Expr::col(account::Column::Credit).add(amount_to_credit),
        )
        .col_expr(
            account::Column::TotalCredit,
            Expr::col(account::Column::TotalCredit).add(amount_to_total_credit),
        )
        .col_expr(account::Column::UpdatedAt, Expr::current_timestamp().into())
        .filter(account::Column::UserId.eq(user_id as i32))
        .exec(txn)
        .await
}

/*
TOPUP: increment both credit, total_credit, and accumulated_topup.
*/

pub(crate) async fn topup_account_txn<C: ConnectionTrait>(
    txn: &C,
    user_id: i32,
    amount: Decimal,
    api_key_limit: u8,
) -> Result<UpdateResult, DbErr> {
    Account::update_many()
        .col_expr(
            account::Column::Credit,
            Expr::col(account::Column::Credit).add(amount),
        )
        .col_expr(
            account::Column::TotalCredit,
            Expr::col(account::Column::TotalCredit).add(amount),
        )
        .col_expr(
            account::Column::AccumulatedTopup,
            Expr::col(account::Column::AccumulatedTopup).add(amount),
        )
        .col_expr(account::Column::ApiKeyLimit, api_key_limit.into())
        .filter(account::Column::UserId.eq(user_id))
        .exec(txn)
        .await
}

/*
DEDUCT
*/

/// Throws 45000 if credit insufficient.
/// NOTE THAT `total_credit` is not affected.
pub(crate) async fn deduct_account_txn<C: ConnectionTrait>(
    txn: &C,
    user_id: u32,
    amount: Decimal,
) -> Result<ExecResult, DbErr> {
    if amount.is_sign_negative() {
        return Err(DbErr::Custom("Cannot deduct netgative amount".to_string()));
    }
    let stmt = Statement::from_sql_and_values(
        txn.get_database_backend(),
        r#"CALL deduct_account(?, ?)"#,
        [(user_id as i32).into(), amount.into()],
    );
    txn.execute(stmt).await
}
