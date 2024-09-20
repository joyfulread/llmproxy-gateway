use sea_orm::sqlx::types::Decimal;
use sea_orm_migration::{prelude::*, schema::*};

use crate::{
    m20240912_095558_create_user_table::User, m20240912_141254_create_api_key_table::ApiKey,
};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                table_auto(PendingTransactions::Table)
                    .col(
                        big_unsigned(PendingTransactions::Id)
                            .auto_increment()
                            .primary_key(),
                    )
                    .col(integer(PendingTransactions::UserId))
                    .col(binary_len(PendingTransactions::ApiKeyId, 32))
                    .col(
                        decimal_len(PendingTransactions::FrozenCredit, 20, 10)
                            .default(Decimal::ZERO),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk-pending_transactions-user_id")
                            .from(PendingTransactions::Table, PendingTransactions::UserId)
                            .to(User::Table, User::Id)
                            .on_delete(ForeignKeyAction::Restrict)
                            .on_update(ForeignKeyAction::Restrict),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk-pending_transactions-api_key")
                            .from(PendingTransactions::Table, PendingTransactions::ApiKeyId)
                            .to(ApiKey::Table, ApiKey::Id)
                            .on_delete(ForeignKeyAction::Restrict)
                            .on_update(ForeignKeyAction::Restrict),
                    )
                    .index(
                        Index::create()
                            .name("idx-pending_transactions-created_at")
                            .col(PendingTransactions::CreatedAt),
                    )
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(PendingTransactions::Table).to_owned())
            .await
    }
}

/// Restrict on both apikey and user
#[derive(DeriveIden)]
enum PendingTransactions {
    Table,
    Id,
    UserId,   // Foreign key restrict
    ApiKeyId, // Foreign key restrict
    FrozenCredit,
    CreatedAt,
}
