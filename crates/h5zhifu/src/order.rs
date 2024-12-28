use crate::{types, UnsignedRequest};

pub async fn create_order(
    client: &reqwest::Client,
    h5_zhifu_uri: &str,
    req: UnsignedRequest<'_>,
    key: &str,
) -> Result<Option<types::ResponseData>, reqwest::Error> {
    let req = req.sign(key);
    let rsp = client.post(h5_zhifu_uri).json(&req).send().await?;
    let rsp = rsp.error_for_status()?;
    let rsp: types::Response = rsp.json().await?;
    if rsp.code != 200 {
        log::error!("Failed to create order: {:?}", rsp);
        return Ok(None);
    }
    Ok(rsp.data)
}

pub async fn create_order_mobile(
    client: &reqwest::Client,
    h5_zhifu_uri: &str,
    req: UnsignedRequest<'_>,
    key: &str,
) -> Result<Option<types::ResponseDataMobile>, reqwest::Error> {
    let req = req.sign(key);
    let rsp = client.post(h5_zhifu_uri).json(&req).send().await?;
    let rsp = rsp.error_for_status()?;
    let rsp: types::ResponseMobile = rsp.json().await?;
    if rsp.code != 200 {
        log::error!("Failed to create order: {:?}", rsp);
        return Ok(None);
    }
    Ok(rsp.data)
}

#[cfg(test)]
mod tests {
    use std::sync::LazyLock;

    use super::*;

    static APP_ID: LazyLock<u64> =
        LazyLock::new(|| dotenvy::var("H5_ZHIFU_APP_ID").unwrap().parse().unwrap());
    static APP_SECRET: LazyLock<String> =
        LazyLock::new(|| dotenvy::var("H5_ZHIFU_APP_SECRET").unwrap());
    static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(reqwest::Client::new);

    #[tokio::test]
    async fn test_create_order() {
        let _ = env_logger::try_init();
        create_order(
            &CLIENT,
            "https://open.h5zhifu.com/api/native",
            UnsignedRequest {
                amount: 500,
                app_id: *APP_ID,
                description: "测试",
                notify_url: "https://payment.finance-survey.cn/_cb",
                out_trade_no: "test-00001",
                pay_type: "wechat",
            },
            &APP_SECRET,
        )
        .await
        .unwrap()
        .unwrap();
    }

    #[tokio::test]
    async fn test_create_order_mobile() {
        let _ = env_logger::try_init();
        create_order_mobile(
            &CLIENT,
            "https://open.h5zhifu.com/api/h5",
            UnsignedRequest {
                amount: 500,
                app_id: *APP_ID,
                description: "测试",
                notify_url: "https://payment.finance-survey.cn/_cb",
                out_trade_no: "test-00001",
                pay_type: "wechat",
            },
            &APP_SECRET,
        )
        .await
        .unwrap()
        .unwrap();
    }
}
