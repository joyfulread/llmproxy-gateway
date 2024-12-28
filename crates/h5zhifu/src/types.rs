use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::{notification::IntOrStr, signature::sign_sorted_kv};

pub struct UnsignedRequest<'a> {
    /// 人民币：分
    pub amount: u64,
    pub app_id: u64,
    pub description: &'a str,
    pub notify_url: &'a str,
    /// Must be unique each time to prevent replay attacks
    pub out_trade_no: &'a str,
    pub pay_type: &'a str,
}

#[derive(Serialize, Debug)]
pub struct Request<'a> {
    amount: u64,
    app_id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    attach: Option<String>,
    description: &'a str,
    notify_url: &'a str,
    out_trade_no: &'a str,
    pay_type: &'a str,
    sign: String,
}

impl<'a> UnsignedRequest<'a> {
    pub fn sign(self, key: &str) -> Request<'a> {
        let sign = self.md5(key);
        Request {
            amount: self.amount,
            app_id: self.app_id,
            attach: None,
            description: self.description,
            notify_url: self.notify_url,
            out_trade_no: self.out_trade_no,
            pay_type: self.pay_type,
            sign,
        }
    }

    fn md5(&self, key: &str) -> String {
        let sig_bytes = sign_sorted_kv(
            [
                ("amount", IntOrStr::Str(self.amount.to_string().as_str())),
                ("app_id", IntOrStr::Str(self.app_id.to_string().as_str())),
                ("description", IntOrStr::Str(self.description)),
                ("notify_url", IntOrStr::Str(self.notify_url)),
                ("out_trade_no", IntOrStr::Str(self.out_trade_no)),
                ("pay_type", IntOrStr::Str(self.pay_type)),
            ]
            .into_iter(),
            key,
        );
        let mut sign = String::with_capacity(sig_bytes.len() * 2);
        let _ = write!(&mut sign, "{:X}", sig_bytes);
        sign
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
pub struct ResponseMobile {
    pub code: i64,
    pub data: Option<ResponseDataMobile>,
    pub msg: String,
}

#[derive(Deserialize, Debug)]
pub struct ResponseDataMobile {
    pub jump_url: String,
    pub expire_time: String,
    pub trade_no: String,
}

#[derive(Deserialize, Serialize, Debug)]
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
