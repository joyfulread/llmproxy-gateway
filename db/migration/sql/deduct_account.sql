CREATE OR REPLACE PROCEDURE deduct_account(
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
