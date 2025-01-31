use chrono::Local;
use entity::{prelude::Transactions, transactions};
use sea_orm::{prelude::*, Set};

use crate::pending_transactions::Finalize;

pub(crate) async fn create_transaction<C: ConnectionTrait>(
    txn: &C,
    finalize: Finalize,
) -> Result<u64, DbErr> {
    let local_date_time = Local::now().naive_local();
    Transactions::insert(transactions::ActiveModel {
        user_id: Set(finalize.api_key_info.user_id as i32),
        api_key_id: Set(finalize.api_key_info.key.to_vec()),
        is_sub_key: Set(finalize.api_key_info.is_sub_key as i8),
        model: Set(finalize.model),
        prompt_tokens: Set(finalize.prompt_tokens),
        completion_tokens: Set(finalize.completion_tokens),
        data_usage: Set(finalize.data_usage),
        token_cost: Set(finalize.token_cost),
        data_cost: Set(finalize.data_cost),
        date_time: Set(local_date_time),
        ..Default::default()
    })
    .exec_without_returning(txn)
    .await
}
