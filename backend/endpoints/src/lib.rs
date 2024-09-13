use std::sync::LazyLock;

use hyper::Uri;

pub static DB_CHECK_EMAIL: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/internal/email"));
pub static DB_USER: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.db/internal/user"));
pub static SEND_EMAIL: LazyLock<Uri> =
    LazyLock::new(|| Uri::from_static("http://internal.email/send_email"));
