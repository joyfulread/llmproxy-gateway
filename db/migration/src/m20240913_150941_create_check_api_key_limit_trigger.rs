use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

const CREATE_TRIGGER: &str = include_str!("../sql/check_api_key_limit_trigger.sql");
const DROP_TRIGGER: &str = r#"DROP TRIGGER IF EXISTS check_api_key_limit;"#;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(CREATE_TRIGGER)
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(DROP_TRIGGER)
            .await?;

        Ok(())
    }
}
