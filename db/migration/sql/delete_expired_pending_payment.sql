CREATE OR REPLACE PROCEDURE delete_old_pending_payments(IN older_than_hours INT)
BEGIN
    DECLARE cutoff_time TIMESTAMP;
    SET cutoff_time = CURRENT_TIMESTAMP - INTERVAL older_than_hours HOUR;

    DELETE FROM pending_payment
    WHERE created_at < cutoff_time;
END
