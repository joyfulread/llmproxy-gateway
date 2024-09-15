use entity::{account, prelude::Account};
use sea_orm::{prelude::*, ExecResult, Statement, UpdateResult};

pub(crate) async fn refund_credit_txn<C: ConnectionTrait>(
    txn: &C,
    user_id: u32,
    amount: Decimal,
) -> Result<UpdateResult, DbErr> {
    Account::update_many()
        .col_expr(
            account::Column::Credit,
            Expr::col(account::Column::Credit).add(amount),
        )
        .col_expr(account::Column::UpdatedAt, Expr::current_timestamp().into())
        .filter(account::Column::UserId.eq(user_id as i32))
        .exec(txn)
        .await
}

async fn _add_credit_txn<C: ConnectionTrait>(
    txn: &C,
    user_id: u32,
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

pub(crate) async fn deduct_credit_txn<C: ConnectionTrait>(
    txn: &C,
    user_id: u32,
    amount: Decimal,
) -> Result<ExecResult, DbErr> {
    let stmt = Statement::from_sql_and_values(
        txn.get_database_backend(),
        r#"CALL account_deduct_credit(?, ?)"#,
        [(user_id as i32).into(), amount.into()],
    );
    txn.execute(stmt).await
}
