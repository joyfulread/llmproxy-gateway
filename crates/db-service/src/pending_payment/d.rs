use entity::{pending_payment, prelude::PendingPayment};
use sea_orm::{prelude::*, DeleteResult};

pub(crate) async fn delete_pending_payment_txn<C: ConnectionTrait>(
    txn: &C,
    uuid: &Uuid,
) -> Result<DeleteResult, DbErr> {
    PendingPayment::delete_many()
        .filter(pending_payment::Column::Id.eq(uuid.as_bytes().as_slice()))
        .exec(txn)
        .await
}
