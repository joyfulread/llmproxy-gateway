use std::fmt::Write as _;

use base64::Engine;
use rand::RngCore;
use serde::{Deserialize, Serialize};

use crate::signature::sign_sorted_kv;

pub struct UnsignedRequest<'a> {
    /// 人民币：分
    pub amount: u64,
    pub app_id: u64,
    pub description: &'a str,
    pub notify_url: &'a str,
    pub out_trade_no: &'a str,
    pub pay_type: &'a str,
}

#[derive(Serialize, Debug)]
pub struct Request<'a> {
    amount: u64,
    app_id: u64,
    attach: String,
    description: &'a str,
    notify_url: &'a str,
    out_trade_no: &'a str,
    pay_type: &'a str,
    sign: String,
}

impl<'a> UnsignedRequest<'a> {
    pub fn sign(self, key: &str) -> Request<'a> {
        let attach = Self::rand_attach();
        let sign = self.md5(&attach, key);
        Request {
            amount: self.amount,
            app_id: self.app_id,
            attach,
            description: self.description,
            notify_url: self.notify_url,
            out_trade_no: self.out_trade_no,
            pay_type: self.pay_type,
            sign,
        }
    }

    fn md5(&self, attach: &str, key: &str) -> String {
        let sig_bytes = sign_sorted_kv(
            [
                ("amount", self.amount.to_string().as_str()),
                ("app_id", self.app_id.to_string().as_str()),
                ("attach", attach),
                ("description", self.description),
                ("notify_url", self.notify_url),
                ("out_trade_no", self.out_trade_no),
                ("pay_type", self.pay_type),
            ]
            .into_iter(),
            key,
        );
        let mut sign = String::with_capacity(sig_bytes.len() * 2);
        let _ = write!(&mut sign, "{:X}", sig_bytes);
        sign
    }

    #[inline]
    fn rand_attach() -> String {
        let mut rand_bytes = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut rand_bytes);
        base64::prelude::BASE64_URL_SAFE_NO_PAD.encode(rand_bytes)
    }
}

#[derive(Deserialize, Debug)]
pub struct Response {
    pub code: i64,
    pub data: Option<ResponseData>,
    pub msg: String,
}

#[derive(Deserialize, Debug)]
pub struct ResponseData {
    pub code_url: String,
    pub expire_time: String,
    pub trade_no: String,
}

#[derive(Deserialize, Debug)]
pub struct Notification<'a> {
    pub amount: i64,
    pub app_id: i64,
    pub attach: Option<&'a str>,
    pub create_time: &'a str,
    pub description: &'a str,
    pub in_trade_no: &'a str,
    pub notify_count: i64,
    pub out_trade_no: &'a str,
    pub pay_time: &'a str,
    pub pay_type: &'a str,
    pub sign: &'a str,
    pub trade_no: &'a str,
    pub trade_type: &'a str,
}
