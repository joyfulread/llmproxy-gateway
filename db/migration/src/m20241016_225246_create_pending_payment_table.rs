use sea_orm_migration::{prelude::*, schema::*};

use crate::m20240912_095558_create_user_table::User;

#[derive(DeriveMigrationName)]
pub struct Migration;

const CREATE_PROCEDURE: &str = include_str!("../sql/delete_expired_pending_payment.sql");

const DROP_PROCEDURE: &str = r#"DROP PROCEDURE IF EXISTS delete_old_pending_payments;"#;

const CREATE_EVENT: &str = r#"
CREATE EVENT IF NOT EXISTS delete_old_pending_payments_event
ON SCHEDULE EVERY 1 HOUR
DO
CALL delete_old_pending_payments(3);
"#;

const DROP_EVENT: &str = r#"DROP EVENT IF EXISTS delete_old_pending_payments_event;"#;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                table_auto(PendingPayment::Table)
                    .col(pk_uuid(PendingPayment::Id))
                    .col(integer(PendingPayment::UserId))
                    .col(decimal_len(PendingPayment::TopupUsdCent, 20, 10))
                    .index(
                        Index::create()
                            .name("idx-pending_payment-created_at")
                            .col(PendingPayment::CreatedAt),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk-pending_payment-user_id")
                            .from(PendingPayment::Table, PendingPayment::UserId)
                            .to(User::Table, User::Id)
                            .on_delete(ForeignKeyAction::Restrict)
                            .on_update(ForeignKeyAction::Restrict),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .get_connection()
            .execute_unprepared(CREATE_PROCEDURE)
            .await?;
        manager
            .get_connection()
            .execute_unprepared(CREATE_EVENT)
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(DROP_EVENT)
            .await?;
        manager
            .get_connection()
            .execute_unprepared(DROP_PROCEDURE)
            .await?;
        manager
            .drop_table(Table::drop().table(PendingPayment::Table).to_owned())
            .await
    }
}

#[derive(DeriveIden)]
pub enum PendingPayment {
    Table,
    Id,
    CreatedAt,
    TopupUsdCent,
    UserId,
}
