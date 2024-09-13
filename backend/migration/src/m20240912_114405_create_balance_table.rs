use sea_orm_migration::{prelude::*, schema::*};

use crate::m20240912_095558_create_user_table::User;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                table_auto(Balance::Table)
                    .col(integer(Balance::UserId).primary_key())
                    .col(decimal_len(Balance::Credit, 20, 10))
                    .col(decimal_len(Balance::AccumulatedTopup, 20, 10))
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk-balance-user_id")
                            .from(Balance::Table, Balance::UserId)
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
            .drop_table(Table::drop().table(Balance::Table).to_owned())
            .await
    }
}

#[derive(DeriveIden)]
enum Balance {
    Table,
    UserId,
    Credit,
    AccumulatedTopup,
}
