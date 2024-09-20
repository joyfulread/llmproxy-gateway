pub use lettre;
use lettre::message::Mailbox;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
pub struct Mail {
    pub from: Mailbox,
    pub to: Mailbox,
    pub subject: String,
    pub body: String,
}

#[cfg(test)]
mod test_send_mail {
    use axum::body::Body;
    use endpoints::MAIL_SEND_EMAIL;
    use h2c_client::{client_h2c, utils::AxumHttpClient as _, H2cClient};
    use hyper::{Method, StatusCode};
    use lettre::message::Mailbox;

    use crate::Mail;

    #[test]
    fn test_send_mail() {
        let rt = tokio::init_runtime(1).unwrap();
        let client: H2cClient<Body> = client_h2c(
            "unix:/tmp/email-service.sock".try_into().unwrap(),
            Default::default(),
        )
        .unwrap();
        assert_eq!(
            rt.block_on(async {
                client
                    .request_json(
                        Method::POST,
                        &MAIL_SEND_EMAIL,
                        &Mail {
                            from: Mailbox::new(
                                Some("LLM4free Support".into()),
                                "support@llm4free.info".parse().unwrap(),
                            ),
                            to: Mailbox::new(None, "leonwang998@foxmail.com".parse().unwrap()),
                            subject: "Welcome to LLM4Free".into(),
                            body: "Your verification code is 1234".into(),
                        },
                    )
                    .await
                    .status()
            }),
            StatusCode::OK
        );
    }
}
