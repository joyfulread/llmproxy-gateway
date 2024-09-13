use sea_orm_migration::{prelude::*, schema::*};

use crate::m20240912_095558_create_user_table::User;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                table_auto(ApiKey::Table)
                    .col(binary_len(ApiKey::Id, 32).primary_key())
                    .col(char_len(ApiKey::FullKey, 87))
                    .col(integer(ApiKey::UserId))
                    .col(json(ApiKey::ModelBlackWhiteList))
                    .col(string_len(ApiKey::Name, 64))
                    .col(boolean(ApiKey::IsSubKey))
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk-api_key-user_id")
                            .from(ApiKey::Table, ApiKey::UserId)
                            .to(User::Table, User::Id)
                            .on_delete(ForeignKeyAction::Cascade)
                            .on_update(ForeignKeyAction::Cascade),
                    )
                    .index(
                        Index::create()
                            .name("idx-api_key-user_id")
                            .col(ApiKey::UserId),
                    )
                    .index(
                        Index::create()
                            .name("idx-api_key-user_id-name")
                            .col(ApiKey::UserId)
                            .col(ApiKey::Name)
                            .unique(),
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
    Name,
    IsSubKey,
}
