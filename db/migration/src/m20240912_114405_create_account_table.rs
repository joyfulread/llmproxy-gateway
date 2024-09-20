use sea_orm::sqlx::types::Decimal;
use sea_orm_migration::{prelude::*, schema::*};

use crate::m20240912_095558_create_user_table::User;

#[derive(DeriveMigrationName)]
pub struct Migration;

pub const INITIAL_API_KEY_LIMIT: u8 = 5;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                table_auto(Account::Table)
                    .col(integer(Account::UserId).primary_key())
                    .col(decimal_len(Account::Credit, 20, 10).default(Decimal::ZERO))
                    .col(decimal_len(Account::TotalCredit, 20, 10).default(Decimal::ZERO))
                    .col(decimal_len(Account::AccumulatedTopup, 20, 10).default(Decimal::ZERO))
                    .col(tiny_unsigned(Account::ApiKeyLimit).default(INITIAL_API_KEY_LIMIT))
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk-account-user_id")
                            .from(Account::Table, Account::UserId)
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
            .drop_table(Table::drop().table(Account::Table).to_owned())
            .await
    }
}

#[derive(DeriveIden)]
pub enum Account {
    Table,
    UserId,
    TotalCredit, // Only change on topup and actual consumption
    Credit,
    AccumulatedTopup,
    ApiKeyLimit,
}
