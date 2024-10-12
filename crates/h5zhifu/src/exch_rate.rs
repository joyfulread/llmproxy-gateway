use std::time::Duration;

use rust_decimal::Decimal;
use serde::Deserialize;
use tokio::sync::watch;

/// GET https://v6.exchangerate-api.com/v6/YOUR-API-KEY/pair/EUR/GBP
const EXCH_RATE_API: &str = "https://v6.exchangerate-api.com/v6/";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

pub async fn usd_cny_exchange_rate(
    client: reqwest::Client,
    api_key: &'static str,
    refresh_interval: Duration,
) -> Result<watch::Receiver<Decimal>, reqwest::Error> {
    let initial_rate = query_usd_cny_exchange_rate(&client, api_key).await?;
    let (tx, rx) = watch::channel(initial_rate);
    spawn_exchange_rate_updater(client, api_key, tx, refresh_interval);
    Ok(rx)
}

fn spawn_exchange_rate_updater(
    client: reqwest::Client,
    api_key: &'static str,
    tx: watch::Sender<Decimal>,
    refresh_interval: Duration,
) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(refresh_interval).await;
            let rate = query_usd_cny_exchange_rate(&client, &api_key).await;
            match rate {
                Ok(rate) => {
                    log::info!("Updated exchange rate: {}", rate);
                    tx.send(rate).unwrap();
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

#[cfg(test)]
mod tests {
    use std::sync::LazyLock;

    use super::*;

    static API_KEY: LazyLock<String> = LazyLock::new(|| dotenvy::var("EXCH_API_KEY").unwrap());
    static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| reqwest::Client::new());

    #[tokio::test]
    async fn test_usd_cny_exchange_rate() {
        let _ = env_logger::try_init();
        let mut rate_receiver =
            usd_cny_exchange_rate(CLIENT.clone(), &API_KEY, Duration::from_secs(1))
                .await
                .unwrap();
        let test_for_duration: Duration = Duration::from_secs(10);
        let _ = tokio::time::timeout(test_for_duration, async {
            loop {
                if let Err(e) = rate_receiver.changed().await {
                    log::error!("Failed to receive exchange rate: {}", e);
                    break;
                }
                log::info!("Current exchange rate: {}", rate_receiver.borrow().clone());
            }
        })
        .await;
    }
}
