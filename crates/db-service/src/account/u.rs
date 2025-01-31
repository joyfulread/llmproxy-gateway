//! The operations in this file are partial and cannot
//! be used without proper combination with others in a transaction.
use entity::{account, prelude::Account};
use sea_orm::{prelude::*, ExecResult, Statement, UpdateResult};

use crate::KEY_LIMIT_POLICY;

use super::get_accumulated_topup_txn;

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
    if amount_to_credit.is_zero() && amount_to_total_credit.is_zero() {
        return Ok(UpdateResult::default());
    }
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
    usd_amount: Decimal,
) -> Result<UpdateResult, DbErr> {
    let api_key_limit = get_key_limit_policy(txn, user_id, usd_amount).await?;
    Account::update_many()
        .col_expr(
            account::Column::Credit,
            Expr::col(account::Column::Credit).add(usd_amount),
        )
        .col_expr(
            account::Column::TotalCredit,
            Expr::col(account::Column::TotalCredit).add(usd_amount),
        )
        .col_expr(
            account::Column::AccumulatedTopup,
            Expr::col(account::Column::AccumulatedTopup).add(usd_amount),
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
pub(crate) async fn deduct_credit_fail_if_insufficient_txn<C: ConnectionTrait>(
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

/*
UTILS
*/
async fn get_key_limit_policy<C: ConnectionTrait>(
    txn: &C,
    user_id: i32,
    usd_amount: Decimal,
) -> Result<u8, DbErr> {
    let accumulated_topup = get_accumulated_topup_txn(txn, user_id).await?;

    let new_accumulated_topup = accumulated_topup + usd_amount;
    let Some(key_limit) = KEY_LIMIT_POLICY.get_policy(&new_accumulated_topup) else {
        log::error!("failed to get policy for KEY_LIMIT_POLICY");
        return Err(DbErr::RecordNotFound(
            "failed to get key limit policy".into(),
        ));
    };
    Ok(key_limit.get())
}
