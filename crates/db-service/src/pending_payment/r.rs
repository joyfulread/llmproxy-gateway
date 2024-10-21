use entity::{pending_payment, prelude::PendingPayment};
use sea_orm::prelude::*;

pub(crate) async fn get_pending_payment_txn<C: ConnectionTrait>(
    txn: &C,
    uuid: &Uuid,
) -> Result<Option<pending_payment::Model>, DbErr> {
    PendingPayment::find()
        .filter(pending_payment::Column::Id.eq(uuid.as_bytes().as_slice()))
        .one(txn)
        .await
}
