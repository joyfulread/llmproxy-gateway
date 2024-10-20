use sea_orm_migration::{prelude::*, schema::*};

use crate::m20240912_095558_create_user_table::User;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                table_auto(Payment::Table)
                    .col(uuid(Payment::Id))
                    .col(integer(Payment::UserId))
                    .col(decimal_len(Payment::TopupUsdCent, 20, 10))
                    .col(json(Payment::Data))
                    .index(
                        Index::create()
                            .name("idx-payment-created_at")
                            .col(Payment::UserId)
                            .col(Payment::CreatedAt)
                            .col(Payment::Id)
                            .primary(),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk-payment-user_id")
                            .from(Payment::Table, Payment::UserId)
                            .to(User::Table, User::Id)
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(Payment::Table).to_owned())
            .await
    }
}

#[derive(DeriveIden)]
enum Payment {
    Table,
    Id,
    CreatedAt,
    TopupUsdCent,
    UserId,
    Data,
}
