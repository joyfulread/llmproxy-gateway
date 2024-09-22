use chrono::{
    format::{DelayedFormat, StrftimeItems},
    DateTime, Days, Local,
};
use sea_orm_migration::{prelude::*, schema::*};

#[derive(DeriveMigrationName)]
pub struct Migration;

const CREATE_EVENT: &str = r#"
CREATE OR REPLACE EVENT transactions_manage_partitions
ON SCHEDULE EVERY 1 DAY
STARTS TIMESTAMP(CURRENT_DATE + INTERVAL 3 HOUR)
DO
BEGIN
    DECLARE partition_name VARCHAR(32);
    DECLARE old_max_date DATE;
    DECLARE CONTINUE HANDLER FOR SQLEXCEPTION BEGIN END;

    # Drop the oldest partition if it exists
    SET old_max_date = CURDATE() - INTERVAL 7 DAY;
    SET partition_name = DATE_FORMAT(old_max_date, 'p%Y%m%d');
    SET @drop_query = CONCAT('ALTER TABLE transactions DROP PARTITION ', partition_name);

    BEGIN
        # Try to execute the drop statement
        PREPARE stmt FROM @drop_query;
        EXECUTE stmt;
        DEALLOCATE PREPARE stmt;
    END;

    # Add a new partition for the day after tomorrow
    SET partition_name = DATE_FORMAT(CURDATE() + INTERVAL 2 DAY, 'p%Y%m%d');
    SET @add_query = CONCAT('ALTER TABLE transactions ADD PARTITION (PARTITION ', partition_name, ' VALUES LESS THAN ("',
                            DATE_FORMAT(CURDATE() + INTERVAL 3 DAY, '%Y-%m-%d'), '"))');
    PREPARE stmt FROM @add_query;
    EXECUTE stmt;
    DEALLOCATE PREPARE stmt;
END;
"#;

const DROP_EVENT: &str = r#"
DROP EVENT IF EXISTS transactions_manage_partitions;
"#;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(Transactions::Table)
                    .if_not_exists()
                    .col(big_unsigned(Transactions::Id).auto_increment())
                    .col(date_time(Transactions::DateTime))
                    .col(integer(Transactions::UserId))
                    .col(binary_len(Transactions::ApiKeyId, 32))
                    .col(boolean(Transactions::IsSubKey))
                    .col(string_len(Transactions::Model, 64))
                    .col(unsigned(Transactions::PromptTokens))
                    .col(unsigned(Transactions::CompletionTokens))
                    .col(unsigned(Transactions::DataUsage))
                    .col(decimal_len(Transactions::TokenCost, 20, 10))
                    .col(decimal_len(Transactions::DataCost, 20, 10))
                    .index(
                        Index::create()
                            .name("idx-transactions-date_time-id")
                            .col(Transactions::Id)
                            .col(Transactions::DateTime)
                            .primary(),
                    )
                    .index(
                        Index::create()
                            .name("idx-transactions-user_id-date_time-id")
                            .col(Transactions::UserId)
                            .col(Transactions::DateTime)
                            .col(Transactions::Id),
                    )
                    .index(
                        Index::create()
                            .name("idx-transactions-user_id-is_sub_key-date_time-id")
                            .col(Transactions::UserId)
                            .col(Transactions::IsSubKey)
                            .col(Transactions::DateTime)
                            .col(Transactions::Id),
                    )
                    .index(
                        Index::create()
                            .name("idx-transactions-api_key_id-date_time-id")
                            .col(Transactions::ApiKeyId)
                            .col(Transactions::DateTime)
                            .col(Transactions::Id),
                    )
                    .extra(partition_extra())
                    .to_owned(),
            )
            .await?;
        manager
            .get_connection()
            .execute_unprepared(CREATE_EVENT)
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(DROP_EVENT)
            .await?;
        manager
            .drop_table(Table::drop().table(Transactions::Table).to_owned())
            .await?;
        Ok(())
    }
}

fn partition_extra() -> String {
    let now = chrono::Local::now();
    format!(
        r#"
        PARTITION BY RANGE COLUMNS(date_time) (
            PARTITION {p_s7} VALUES LESS THAN ('{d_s6}'),
            PARTITION {p_s6} VALUES LESS THAN ('{d_s5}'),
            PARTITION {p_s5} VALUES LESS THAN ('{d_s4}'),
            PARTITION {p_s4} VALUES LESS THAN ('{d_s3}'),
            PARTITION {p_s3} VALUES LESS THAN ('{d_s2}'),
            PARTITION {p_s2} VALUES LESS THAN ('{d_s1}'),
            PARTITION {p_s1} VALUES LESS THAN ('{d}'),
            PARTITION {p} VALUES LESS THAN ('{d_a1}'),
            PARTITION {p_a1} VALUES LESS THAN ('{d_a2}')
        )
        "#,
        p_s7 = partition_name(now - Days::new(7)),
        d_s6 = date_of(now - Days::new(6)),
        p_s6 = partition_name(now - Days::new(6)),
        d_s5 = date_of(now - Days::new(5)),
        p_s5 = partition_name(now - Days::new(5)),
        d_s4 = date_of(now - Days::new(4)),
        p_s4 = partition_name(now - Days::new(4)),
        d_s3 = date_of(now - Days::new(3)),
        p_s3 = partition_name(now - Days::new(3)),
        d_s2 = date_of(now - Days::new(2)),
        p_s2 = partition_name(now - Days::new(2)),
        d_s1 = date_of(now - Days::new(1)),
        p_s1 = partition_name(now - Days::new(1)),
        d = date_of(now),
        p = partition_name(now),
        d_a1 = date_of(now + Days::new(1)),
        p_a1 = partition_name(now + Days::new(1)),
        d_a2 = date_of(now + Days::new(2)),
    )
}

fn date_of(time: DateTime<Local>) -> DelayedFormat<StrftimeItems<'static>> {
    time.format("%Y-%m-%d")
}

fn partition_name(time: DateTime<Local>) -> DelayedFormat<StrftimeItems<'static>> {
    time.format("p%Y%m%d")
}

#[derive(DeriveIden)]
enum Transactions {
    Table,
    Id,
    UserId,
    ApiKeyId,
    IsSubKey,
    Model,
    DateTime,
    PromptTokens,
    CompletionTokens,
    DataUsage,
    TokenCost,
    DataCost,
}
