use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

const CREATE_PROCEDURE: &str = r#"
CREATE OR REPLACE PROCEDURE account_deduct_credit(
    IN p_user_id INT,
    IN p_amount DECIMAL(20, 10)
)
BEGIN
    DECLARE current_credit DECIMAL(20, 10);

    -- Get the current credit
    SELECT credit INTO current_credit FROM account WHERE user_id = p_user_id;

    -- Check if current credit is sufficient
    IF current_credit IS NULL THEN
        SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'Account not found';
    ELSEIF current_credit < p_amount THEN
        SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'Insufficient credit';
    ELSE
        -- Deduct the credit
        UPDATE account
        SET credit = credit - p_amount,
            updated_at = CURRENT_TIMESTAMP
        WHERE user_id = p_user_id;
    END IF;
END;
"#;

const DROP_PROCEDURE: &str = r#"
DROP PROCEDURE IF EXISTS account_deduct_credit;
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
