use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

const CREATE_PROCEDURE: &str = r#"
CREATE OR REPLACE PROCEDURE delete_api_key(
    IN p_api_key_id BINARY(32),
    IN p_user_id INT,
    OUT o_credit DECIMAL(20, 10)
)
BEGIN
    DECLARE v_credit DECIMAL(20, 10);
    DECLARE v_db_user_id INT;

    -- Retrieve user_id and credit in a single query
    SELECT user_id, credit
    INTO v_db_user_id, v_credit
    FROM api_key
    WHERE id = p_api_key_id;

    -- Check if the api_key_id does not exist
    IF v_db_user_id IS NULL THEN
        SIGNAL SQLSTATE '45000'
        SET MESSAGE_TEXT = 'API key does not exist';
    -- Check if the provided user_id matches the one in the table
    ELSEIF v_db_user_id != p_user_id THEN
        SIGNAL SQLSTATE '45000'
        SET MESSAGE_TEXT = 'User does not own the API key';
    ELSE
        -- Assign the credit to the OUT parameter
        SET o_credit = v_credit;

        -- Delete the API key
        DELETE FROM api_key
        WHERE id = p_api_key_id;
    END IF;
END;
"#;

const DROP_PROCEDURE: &str = r#"
DROP PROCEDURE IF EXISTS delete_api_key;
"#;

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
