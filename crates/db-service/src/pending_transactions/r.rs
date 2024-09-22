use entity::{pending_transactions, prelude::PendingTransactions};
use sea_orm::{prelude::*, QuerySelect};

pub(crate) async fn get_freeze_credit<C: ConnectionTrait>(
    txn: &C,
    txid: u64,
) -> Result<Option<Decimal>, DbErr> {
    PendingTransactions::find()
        .filter(pending_transactions::Column::Id.eq(txid))
        .select_only()
        .column(pending_transactions::Column::FrozenCredit)
        .into_tuple()
        .one(txn)
        .await
}

pub(crate) async fn get_pending_tx<C: ConnectionTrait>(
    txn: &C,
    txid: u64,
) -> Result<Option<(Decimal, u32, Vec<u8>)>, DbErr> {
    PendingTransactions::find()
        .filter(pending_transactions::Column::Id.eq(txid))
        .select_only()
        .columns([
            pending_transactions::Column::FrozenCredit,
            pending_transactions::Column::UserId,
            pending_transactions::Column::ApiKeyId,
        ])
        .into_tuple()
        .one(txn)
        .await
}

pub(crate) async fn get_all_txid_older_than<C: ConnectionTrait>(
    txn: &C,
    older_than: chrono::Duration,
) -> Result<Vec<u64>, DbErr> {
    let some_time_ealier = chrono::Utc::now() - older_than;

    PendingTransactions::find()
        .filter(pending_transactions::Column::CreatedAt.lt(some_time_ealier))
        .select_only()
        .column(pending_transactions::Column::Id)
        .into_tuple()
        .all(txn)
        .await
}
