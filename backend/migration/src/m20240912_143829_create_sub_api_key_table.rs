use sea_orm_migration::{prelude::*, schema::*};

use crate::m20240912_141254_create_api_key_table::ApiKey;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                table_auto(SubApiKey::Table)
                    .col(binary_len(SubApiKey::Id, 32).primary_key())
                    .col(decimal_len(SubApiKey::Credit, 20, 10))
                    .col(decimal_len(SubApiKey::AccumulatedConsumption, 20, 10))
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk-sub_api_key-api_key")
                            .from(SubApiKey::Table, SubApiKey::Id)
                            .to(ApiKey::Table, ApiKey::Id)
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(SubApiKey::Table).to_owned())
            .await
    }
}

#[derive(DeriveIden)]
enum SubApiKey {
    Table,
    Id,
    Credit,
    AccumulatedConsumption,
}
