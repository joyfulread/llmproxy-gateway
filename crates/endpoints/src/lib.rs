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
pub static DB_SPEND_SUB_API_KEY: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/spend_sub_api_key"));
pub static DB_DELETE_API_KEY: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/delete_api_key"));
pub static DB_GET_ACCOUNT: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/get_account"));
pub static DB_SPEND_ACCOUNT: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/spend_account"));
pub static DB_CREATE_PENDING_TRANSACTION: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/create_pending_transaction"));
pub static DB_FREEZE_CREDIT: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/freeze_credit"));
pub static DB_FINALIZE_TRANSACTION: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/finalize_transaction"));

// mail service
pub static MAIL_SEND_EMAIL: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.email/send_email"));

// openai proxy master
pub static PROXY_INIT_TX: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.proxy-master/init_tx"));
pub static PROXY_DATA_USAGE: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.proxy-master/data_usage"));
pub static PROXY_DEDUCT_CREDIT: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.proxy-master/deduct_credit"));
pub static PROXY_FINISH_TX: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.proxy-master/finish_tx"));
