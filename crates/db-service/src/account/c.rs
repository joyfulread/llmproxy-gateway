use entity::account;
use sea_orm::{prelude::*, Set};

pub async fn create_account_txn<C: ConnectionTrait>(
    txn: &C,
    user_id: u32,
) -> Result<account::Model, DbErr> {
    let model = account::ActiveModel {
        user_id: Set(user_id as i32),
        ..Default::default()
    };
    model.insert(txn).await
}
