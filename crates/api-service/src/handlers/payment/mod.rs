mod list_payment;
mod query_price;
mod topup_by_mobile;
mod topup_by_qr;
mod topup_cb;

pub use list_payment::list_payment;
pub use query_price::query_price;
pub use topup_by_mobile::topup_account_mobile;
pub use topup_by_qr::topup_account_qr;
pub use topup_cb::topup_account_cb;

use axum::response::Response;
use endpoints::DB_CREATE_PENDING_PAYMENT;
use h2c_client::utils::AxumHttpClient as _;
use hyper::Method;
use rust_decimal::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;

#[derive(Deserialize, Serialize, Debug, PartialEq, Eq)]
pub enum TopupRequest {
    Usd1,
    Usd2,
    Usd5,
    Usd10,
    Usd20,
    Usd50,
    Usd100,
}

impl TopupRequest {
    fn as_usd_cent(&self) -> Decimal {
        match self {
            Self::Usd1 => Decimal::new(100, 0),
            Self::Usd2 => Decimal::new(200, 0),
            Self::Usd5 => Decimal::new(500, 0),
            Self::Usd10 => Decimal::new(1000, 0),
            Self::Usd20 => Decimal::new(2000, 0),
            Self::Usd50 => Decimal::new(5000, 0),
            Self::Usd100 => Decimal::new(10000, 0),
        }
    }

    fn as_str(&self) -> &'static str {
        match self {
            Self::Usd1 => "$1",
            Self::Usd2 => "$2",
            Self::Usd5 => "$5",
            Self::Usd10 => "$10",
            Self::Usd20 => "$20",
            Self::Usd50 => "$50",
            Self::Usd100 => "$100",
        }
    }
}

#[derive(Serialize)]
pub struct PayData {
    id: Uuid,
    data: String,
}

#[derive(Serialize, Debug)]
pub enum PaymentData<'a> {
    H5ZhifuNotificationV1(&'a h5zhifu::Notification<'a>),
}

#[derive(Serialize)]
pub struct CreatePendingPayment<'a> {
    id: &'a uuid::Uuid,
    user_id: u32,
    topup_usd_cent: Decimal,
}

async fn create_pending_payment(
    app: &AppState,
    create: CreatePendingPayment<'_>,
) -> Result<(), Response> {
    let rsp = app
        .db_client
        .request_json(Method::POST, &DB_CREATE_PENDING_PAYMENT, &create)
        .await;
    if !rsp.status().is_success() {
        return Err(rsp);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_topup_request_deserialization() {
        let json_values = vec![
            (r#""Usd1""#, TopupRequest::Usd1),
            (r#""Usd2""#, TopupRequest::Usd2),
            (r#""Usd5""#, TopupRequest::Usd5),
            (r#""Usd10""#, TopupRequest::Usd10),
            (r#""Usd20""#, TopupRequest::Usd20),
            (r#""Usd50""#, TopupRequest::Usd50),
            (r#""Usd100""#, TopupRequest::Usd100),
        ];

        for (json_str, expected_variant) in json_values {
            let deserialized: TopupRequest =
                serde_json::from_str(json_str).expect("Deserialization failed");
            assert_eq!(
                deserialized, expected_variant,
                "Deserialization did not yield the expected variant for input: {}",
                json_str
            );
        }
    }
}
