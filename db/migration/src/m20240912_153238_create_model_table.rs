//! This table is mainly for price adjustment.
//! But is should be cached
use sea_orm_migration::{prelude::*, schema::*};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                table_auto(Model::Table)
                    .col(string_len(Model::Id, 64).primary_key())
                    .col(decimal_len(Model::InputTokenPrice, 20, 10))
                    .col(decimal_len(Model::OutputTokenPrice, 20, 10))
                    .col(unsigned(Model::MaxInputTokens))
                    .col(unsigned(Model::MaxOutputTokens))
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(Model::Table).to_owned())
            .await
    }
}

/// InputTokenPrice: dollar per token
/// OutputTokenPrice: dollar per token
#[derive(DeriveIden)]
enum Model {
    Table,
    Id,
    InputTokenPrice,
    OutputTokenPrice,
    MaxInputTokens,
    MaxOutputTokens,
}
