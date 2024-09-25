use chrono::Local;
use entity::{prelude::UserDailyUsage, user_daily_usage};
use sea_orm::{prelude::*, sea_query::OnConflict, Set};

pub(crate) async fn upsert_user_daily_usage_txn<C: ConnectionTrait>(
    txn: &C,
    user_id: u32,
    token_cost: Decimal,
    data_cost: Decimal,
) -> Result<(), DbErr> {
    let date = Local::now().date_naive();
    UserDailyUsage::insert(user_daily_usage::ActiveModel {
        user_id: Set(user_id as i32),
        date: Set(date),
        token_cost: Set(token_cost),
        data_cost: Set(data_cost),
    })
    .on_conflict(
        OnConflict::columns([
            user_daily_usage::Column::UserId,
            user_daily_usage::Column::Date,
        ])
        .value(
            user_daily_usage::Column::TokenCost,
            Expr::col(user_daily_usage::Column::TokenCost).add(token_cost),
        )
        .value(
            user_daily_usage::Column::DataCost,
            Expr::col(user_daily_usage::Column::DataCost).add(data_cost),
        )
        .to_owned(),
    )
    .exec(txn)
    .await?;
    Ok(())
}
