use sea_orm_migration::{prelude::*, schema::*};

use crate::m20240912_095558_create_user_table::User;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                table_auto(Transacions::Table)
                    .col(big_unsigned(Transacions::Id).auto_increment().primary_key())
                    .col(integer(Transacions::UserId))
                    .col(binary_len(Transacions::ApiKeyId, 32))
                    .col(unsigned(Transacions::PromptTokens))
                    .col(unsigned(Transacions::CompletionTokens))
                    .col(unsigned(Transacions::DataUsage))
                    .col(decimal_len(Transacions::TokenCost, 20, 10))
                    .col(decimal_len(Transacions::DataCost, 20, 10))
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk-transactions-user_id")
                            .from(Transacions::Table, Transacions::UserId)
                            .to(User::Table, User::Id)
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::Cascade),
                    )
                    .index(
                        Index::create()
                            .name("idx-transactions-user_id")
                            .col(Transacions::UserId),
                    )
                    .index(
                        Index::create()
                            .name("idx-transactions-api_key_id")
                            .col(Transacions::ApiKeyId),
                    )
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(Transacions::Table).to_owned())
            .await
    }
}

#[derive(DeriveIden)]
enum Transacions {
    Table,
    Id,
    UserId,
    ApiKeyId,
    PromptTokens,
    CompletionTokens,
    DataUsage,
    TokenCost,
    DataCost,
}
