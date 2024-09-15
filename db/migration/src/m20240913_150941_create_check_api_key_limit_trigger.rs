use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

const CREATE_TRIGGER: &str = r#"
CREATE OR REPLACE TRIGGER check_api_key_limit
BEFORE INSERT ON api_key
FOR EACH ROW
BEGIN
    DECLARE key_count INT;
    DECLARE max_keys INT;
    DECLARE error_msg TEXT;

    -- Get the current count of API keys for the user
    SELECT COUNT(*) INTO key_count
    FROM api_key
    WHERE user_id = NEW.user_id;

    -- Fetch the limit for the maximum number of API keys from the user table
    SELECT api_key_limit INTO max_keys
    FROM account
    WHERE user_id = NEW.user_id;

    -- Check if the user has reached the limit
    IF key_count >= max_keys THEN
        SELECT CONCAT('User cannot have more than ', max_keys, ' API keys') INTO error_msg;
        SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = error_msg;
    END IF;
END;
"#;

const DROP_TRIGGER: &str = r#"
DROP TRIGGER IF EXISTS check_api_key_limit;
"#;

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
