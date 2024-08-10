use prometheus::{register_int_counter, IntCounter};
use std::sync::LazyLock;

pub static GATEWAY_REQUESTS_TOTAL: LazyLock<IntCounter> = LazyLock::new(|| {
    register_int_counter!(
        "gateway_requests_total",
        "This metric measures the total number of requests to the gateway",
    )
    .unwrap()
});

pub static GATEWAY_ERROR_COUNT: LazyLock<IntCounter> = LazyLock::new(|| {
    register_int_counter!(
        "gateway_error_count",
        "This metric measures the total number of errors of the gateway",
    )
    .unwrap()
});

pub static GATEWAY_REQUESTS_PUBLIC: LazyLock<IntCounter> = LazyLock::new(|| {
    register_int_counter!(
        "gateway_requests_public",
        "This metric measures the number of requests to public api",
    )
    .unwrap()
});

pub static GATEWAY_REQUESTS_PRIVATE: LazyLock<IntCounter> = LazyLock::new(|| {
    register_int_counter!(
        "gateway_requests_private",
        "This metric measures the number of requests to private api",
    )
    .unwrap()
});

pub static GATEWAY_REQUESTS_TOO_MANY_REQUESTS: LazyLock<IntCounter> = LazyLock::new(|| {
    register_int_counter!(
        "gateway_requests_too_many_requests",
        "This metric measures the number of requests throttled by rate limiter",
    )
    .unwrap()
});

pub static GATEWAY_REQUESTS_UNAUTHORIZED: LazyLock<IntCounter> = LazyLock::new(|| {
    register_int_counter!(
        "gateway_requests_unauthorized",
        "This metric measures the number of requests failed by authentication",
    )
    .unwrap()
});

pub static GATEWAY_REQUESTS_NOT_FOUND: LazyLock<IntCounter> = LazyLock::new(|| {
    register_int_counter!(
        "gateway_requests_not_found",
        "This metric measures the number of requests with invalid host or path",
    )
    .unwrap()
});

pub static GATEWAY_REQUESTS_METHOD_NOT_ALLOWED: LazyLock<IntCounter> = LazyLock::new(|| {
    register_int_counter!(
        "gateway_requests_method_not_allowed",
        "This metric measures the number of requests with method not allowed",
    )
    .unwrap()
});

pub static GATEWAY_REQUESTS_BAD_REQUEST: LazyLock<IntCounter> = LazyLock::new(|| {
    register_int_counter!(
        "gateway_requests_bad_request",
        "This metric measures the number of requests of malformat such as missing host",
    )
    .unwrap()
});

pub static GATEWAY_REQUESTS_PAYLOAD_TOO_LARGE: LazyLock<IntCounter> = LazyLock::new(|| {
    register_int_counter!(
        "gateway_requests_payload_too_large",
        "This metric measures the number of requests failed by body size limit",
    )
    .unwrap()
});
