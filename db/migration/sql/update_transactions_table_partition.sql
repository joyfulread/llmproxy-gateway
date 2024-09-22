CREATE OR REPLACE PROCEDURE update_transactions_table_partition()
BEGIN
    DECLARE partition_name_var VARCHAR(32);
    DECLARE check_date DATE;
    DECLARE end_date DATE;
    DECLARE current_partition_count INT DEFAULT 0;

    DECLARE drop_done INT DEFAULT 0;
    DECLARE cur CURSOR FOR
        SELECT PARTITION_NAME
        FROM INFORMATION_SCHEMA.PARTITIONS
        WHERE TABLE_NAME = 'transactions'
          AND REPLACE(PARTITION_NAME, 'p', '') <= CURDATE() - INTERVAL 8 DAY;
    DECLARE CONTINUE HANDLER FOR NOT FOUND SET drop_done = 1;
    DECLARE CONTINUE HANDLER FOR SQLEXCEPTION BEGIN END;

    OPEN cur;

    drop_loop: LOOP
        FETCH cur INTO partition_name_var;
        IF drop_done THEN
            LEAVE drop_loop;
        END IF;

        SET @drop_query = CONCAT('ALTER TABLE transactions DROP PARTITION ', partition_name_var);
        PREPARE stmt FROM @drop_query;
        EXECUTE stmt;
        DEALLOCATE PREPARE stmt;
    END LOOP;

    CLOSE cur;

    -- Add partitions for the range (-7 days) to (+2 days)
    SET end_date = CURDATE() + INTERVAL 2 DAY;

    check_loop: LOOP
        SET check_date = CURDATE() - INTERVAL 7 DAY + INTERVAL current_partition_count DAY;
        IF check_date > end_date THEN
            LEAVE check_loop;
        END IF;

        SET partition_name_var = DATE_FORMAT(check_date, 'p%Y%m%d');
        SET @exists_query = CONCAT('SELECT COUNT(1) INTO @exists FROM INFORMATION_SCHEMA.PARTITIONS WHERE TABLE_NAME = "transactions" AND PARTITION_NAME = "', partition_name_var, '"');
        PREPARE stmt FROM @exists_query;
        EXECUTE stmt;
        DEALLOCATE PREPARE stmt;

        IF @exists = 0 THEN
            SET @add_query = CONCAT('ALTER TABLE transactions ADD PARTITION (PARTITION ', partition_name_var, ' VALUES LESS THAN ("', DATE_FORMAT(check_date + INTERVAL 1 DAY, '%Y-%m-%d'), '"))');
            PREPARE stmt FROM @add_query;
            EXECUTE stmt;
            DEALLOCATE PREPARE stmt;
        END IF;

        SET current_partition_count = current_partition_count + 1;
    END LOOP;
END
