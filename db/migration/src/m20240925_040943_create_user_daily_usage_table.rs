use sea_orm_migration::{prelude::*, schema::*};

use crate::m20240912_095558_create_user_table::User;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(UserDailyUsage::Table)
                    .if_not_exists()
                    .col(integer(UserDailyUsage::UserId))
                    .col(date(UserDailyUsage::Date))
                    .col(decimal_len(UserDailyUsage::TokenCost, 20, 10))
                    .col(decimal_len(UserDailyUsage::DataCost, 20, 10))
                    .index(
                        Index::create()
                            .name("idx-user_aggregate_transactions-user_id-date")
                            .col(UserDailyUsage::UserId)
                            .col(UserDailyUsage::Date)
                            .primary(),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk-user_aggregate_transactions-user_id")
                            .from(UserDailyUsage::Table, UserDailyUsage::UserId)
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
            .drop_table(Table::drop().table(UserDailyUsage::Table).to_owned())
            .await
    }
}

#[derive(DeriveIden)]
enum UserDailyUsage {
    Table,
    Date,
    UserId,
    TokenCost,
    DataCost,
}
