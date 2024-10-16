use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use rust_decimal::Decimal;
use serde::Deserialize;

/// GET https://v6.exchangerate-api.com/v6/YOUR-API-KEY/pair/EUR/GBP
const EXCH_RATE_API: &str = "https://v6.exchangerate-api.com/v6/";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub struct ExchangeRate {
    rate: Arc<Mutex<Decimal>>,
}

impl ExchangeRate {
    pub async fn init(
        client: reqwest::Client,
        api_key: &'static str,
        refresh_interval: Duration,
    ) -> Result<Self, reqwest::Error> {
        let initial_rate = query_usd_cny_exchange_rate(&client, api_key).await?;
        let rate = Arc::new(Mutex::new(initial_rate));
        spawn_exchange_rate_updater(client, api_key, &rate, refresh_interval);
        Ok(ExchangeRate { rate })
    }

    /// USD cent to RMB 分
    pub fn usd_cent_to_rmb_fen(&self, usd_cent: Decimal) -> Decimal {
        let rate = self.rate.lock().unwrap().clone();
        (rate * usd_cent).ceil()
    }
}

fn spawn_exchange_rate_updater(
    client: reqwest::Client,
    api_key: &'static str,
    rate: &Arc<Mutex<Decimal>>,
    refresh_interval: Duration,
) {
    let rate = rate.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(refresh_interval).await;
            let update = query_usd_cny_exchange_rate(&client, &api_key).await;
            match update {
                Ok(update) => {
                    log::info!("Updated exchange rate: {}", update);
                    *rate.lock().unwrap() = update;
                }
                Err(e) => {
                    log::error!("Failed to update exchange rate: {}", e);
                }
            }
        }
    });
}

#[derive(Deserialize)]
struct ConversionRate {
    conversion_rate: Decimal,
}

async fn query_usd_cny_exchange_rate(
    client: &reqwest::Client,
    api_key: &str,
) -> Result<Decimal, reqwest::Error> {
    let url = format!("{}/{}/pair/USD/CNY", EXCH_RATE_API, api_key);
    let resp = client.get(&url).timeout(REQUEST_TIMEOUT).send().await?;
    let rate: ConversionRate = resp.json().await?;
    Ok(rate.conversion_rate)
}
