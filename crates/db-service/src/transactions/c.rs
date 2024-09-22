use chrono::Local;
use entity::{prelude::Transactions, transactions};
use sea_orm::{prelude::*, Set};

use super::ApiKeyInfo;

#[allow(clippy::too_many_arguments)]
pub(crate) async fn create_transaction<C: ConnectionTrait>(
    txn: &C,
    api_key_info: ApiKeyInfo,
    model: String,
    prompt_tokens: u32,
    completion_tokens: u32,
    data_usage: u32,
    token_cost: Decimal,
    data_cost: Decimal,
) -> Result<u64, DbErr> {
    let local_date_time = Local::now().naive_local();
    log::info!("new transaction created at {}", local_date_time);
    Transactions::insert(transactions::ActiveModel {
        user_id: Set(api_key_info.user_id as i32),
        api_key_id: Set(api_key_info.key.to_vec()),
        is_sub_key: Set(api_key_info.is_sub_key as i8),
        model: Set(model),
        prompt_tokens: Set(prompt_tokens),
        completion_tokens: Set(completion_tokens),
        data_usage: Set(data_usage),
        token_cost: Set(token_cost),
        data_cost: Set(data_cost),
        date_time: Set(local_date_time),
        ..Default::default()
    })
    .exec_without_returning(txn)
    .await
}
