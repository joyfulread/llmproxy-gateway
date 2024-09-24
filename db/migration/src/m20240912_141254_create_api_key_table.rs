use sea_orm_migration::{prelude::*, schema::*};

use crate::m20240912_095558_create_user_table::User;
use crate::m20240912_114405_create_account_table::Account;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(ApiKey::Table)
                    .if_not_exists()
                    .col(timestamp(ApiKey::CreatedAt).default(Expr::current_timestamp()))
                    .col(timestamp_null(ApiKey::UpdatedAt)) // when created, this is null
                    .col(binary_len(ApiKey::Id, 32).primary_key())
                    .col(char_len(ApiKey::FullKey, 87))
                    .col(integer(ApiKey::UserId))
                    .col(json_null(ApiKey::ModelBlackWhiteList))
                    .col(string_len_null(ApiKey::Tag, 62))
                    .col(decimal_len_null(ApiKey::Credit, 20, 10))
                    .col(decimal_len_null(ApiKey::AccumulatedTopup, 20, 10))
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk-api_key-user_id")
                            .from(ApiKey::Table, ApiKey::UserId)
                            .to(User::Table, User::Id)
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk-api_key-account")
                            .from(ApiKey::Table, ApiKey::UserId)
                            .to(Account::Table, Account::UserId)
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::Cascade),
                    )
                    .index(
                        Index::create()
                            .name("idx-api_key-user_id")
                            .col(ApiKey::UserId),
                    )
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(ApiKey::Table).to_owned())
            .await
    }
}

/// FullKey: `{base64_nopad(id)}.{base64_nopad(hmac_sha256(secret, id))}`,
/// which results in 87 chars.
#[derive(DeriveIden)]
pub enum ApiKey {
    Table,
    Id,
    FullKey,
    UserId,
    ModelBlackWhiteList,
    Tag,
    Credit,
    AccumulatedTopup,
    CreatedAt,
    UpdatedAt,
}
