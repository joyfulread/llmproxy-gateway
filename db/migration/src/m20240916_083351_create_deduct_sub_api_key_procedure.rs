use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

const CREATE_PROCEDURE: &str = include_str!("../sql/deduct_sub_api_key.sql");
const DROP_PROCEDURE: &str = r#"DROP PROCEDURE IF EXISTS api_key_deduct_credit;"#;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(CREATE_PROCEDURE)
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(DROP_PROCEDURE)
            .await?;
        Ok(())
    }
}
