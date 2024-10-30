use std::sync::LazyLock;

use hyper::Uri;

// db service
pub static DB_USER: LazyLock<Uri> = LazyLock::new(|| Uri::from_static("http://internal.db/user"));
pub static DB_CHECK_EMAIL: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/check_email_exists"));
pub static DB_CREATE_API_KEY: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/create_api_key"));
pub static DB_CREATE_SUB_API_KEY: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/create_sub_api_key"));
pub static DB_LIST_API_KEY: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/list_api_key"));
pub static DB_GET_API_KEY_DETAILS: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/get_api_key_details"));
pub static DB_UPDATE_API_KEY_DETAILS: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/update_api_key_details"));
pub static DB_TOPUP_SUB_API_KEY: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/topup_sub_api_key"));
pub static DB_DELETE_API_KEY: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/delete_api_key"));
pub static DB_GET_ACCOUNT: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/get_account"));
pub static DB_GET_ACCUMULATED_TOPUP: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/get_accumulated_topup"));
pub static DB_CREATE_PENDING_PAYMENT: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/create_pending_payment"));
pub static DB_FINALIZE_PAYMENT: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/finalize_payment"));
pub static DB_GET_PAYMENT: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/get_payment"));
pub static DB_GET_PAYMENT_BY_ID: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/get_payment_by_id"));
pub static DB_GET_DAILY_USAGE: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/get_daily_usage"));
pub static DB_CREATE_PENDING_TRANSACTION: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/create_pending_transaction"));
pub static DB_REFUND_PENDING_TRANSACTION: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/refund_pending_transaction"));
pub static DB_FREEZE_CREDIT: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/freeze_credit"));
pub static DB_FINALIZE_TRANSACTION: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/finalize_transaction"));
pub static DB_GET_TRANSACTIONS_BY_USER_ID: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/get_transactions_by_user_id"));
pub static DB_GET_TRANSACTIONS_BY_API_KEY: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/get_transactions_by_api_key"));

// mail service
pub static MAIL_SEND_EMAIL: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.email/send_email"));

// key manager
pub static KEY_MANAGER_GET_API_KEY: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.key_manager/get_api_key"));
pub static KEY_MANAGER_UPDATE_RATE_LIMIT: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.key_manager/update_rate_limit"));

// payment
pub const H5_ZHIFU_NOTIFICATION: &str = "https://payment.finance-survey.cn/_cb";
