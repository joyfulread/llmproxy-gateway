use email_service::{lettre::message::Mailbox, Mail};
use endpoints::MAIL_SEND_EMAIL;
use h2c_client::utils::AxumHttpClient as _;
use hyper::Method;
use rust_decimal::Decimal;
use uuid::Uuid;

use crate::{handlers::payment::topup_cb::FinalizeResponse, AppState, CONF};

const SUBJECT: &str = "成功充值🎉";

impl AppState {
    pub(crate) async fn send_topup_email(
        &self,
        order_id: &Uuid,
        finalize: &FinalizeResponse,
    ) -> Result<(), ()> {
        let Ok(to_address) = finalize.email.parse() else {
            log::error!(
                "failed to send topup email: invalid mail address ({})",
                finalize.email
            );
            return Err(());
        };
        let rsp = self
            .email_client
            .request_json(
                Method::POST,
                &MAIL_SEND_EMAIL,
                &Mail {
                    from: CONF.support_mailbox.clone(),
                    to: Mailbox::new(None, to_address),
                    subject: SUBJECT.into(),
                    body: topup_mail_body(
                        &finalize.topup_amount,
                        order_id,
                        &finalize.credit,
                        &finalize.total_credit,
                    ),
                },
            )
            .await;

        if !rsp.status().is_success() {
            log::error!("failed to send mail to user, code: {}", rsp.status());
            return Err(());
        }

        Ok(())
    }
}

#[inline]
fn topup_mail_body(
    topup_amount: &Decimal,
    order_id: &Uuid,
    credit: &Decimal,
    total_credit: &Decimal,
) -> String {
    format!(
        r#"
        <html>
            <head>
                <style>
                    body {{
                        font-family: Arial, sans-serif;
                        background-color: #f9f9f9;
                        color: #333;
                        margin: 0;
                        padding: 20px;
                    }}
                    h2 {{
                        color: #4caf50;
                    }}
                    .container {{
                        max-width: 600px;
                        margin: auto;
                        background: white;
                        border-radius: 8px;
                        box-shadow: 0 2px 10px #ccc;
                        padding: 20px;
                    }}
                    .amount,
                    .balance {{
                        text-align: center;
                        padding: 15px;
                        font-size: 20px;
                        background-color: #e7f3fe;
                        border: 1px solid #a3d7ff;
                        border-radius: 5px;
                        color: #31708f;
                        margin: 15px 0;
                    }}
                    footer {{
                        margin-top: 20px;
                        font-size: 12px;
                        text-align: center;
                        color: #aaa;
                    }}
                </style>
            </head>
            <body>
                <div class="container">
                    <h2>充值成功</h2>
                    <p>感谢您使用LLM4FREE😊</p>
                    <p>您的充值金额为：</p>
                    <div class="amount">${}</div>
                    <p>您当前的余额为：</p>
                    <div class="balance">${}</div>
                    <p>您当前的总余额为（包含子密钥）：</p>
                    <div class="balance">${}</div>
                    <p>账单编号：</p>
                    <div class="amount">{}</div>
                </div>
                <footer>&copy; 2024 LLM4FREE. All rights reserved.</footer>
            </body>
        </html>
        "#,
        topup_amount.trunc_with_scale(2),
        credit.trunc_with_scale(2),
        total_credit.trunc_with_scale(2),
        order_id
    )
}
