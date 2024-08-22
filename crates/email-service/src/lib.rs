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
    use axum::{body::Body, http::HeaderValue};
    use h2c_client::{client_h2c, H2cClient};
    use hyper::{header::CONTENT_TYPE, Method, Request, StatusCode, Version};
    use lettre::message::Mailbox;
    use mime::APPLICATION_JSON;

    use crate::Mail;

    #[test]
    fn test_send_mail() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let client: H2cClient<Body> = client_h2c(
            "unix:/tmp/email-service.sock".try_into().unwrap(),
            Default::default(),
        )
        .unwrap();
        let mail = serde_json::to_string(&Mail {
            from: Mailbox::new(
                Some("LLM4free Support".into()),
                "support@llm4free.com".parse().unwrap(),
            ),
            to: Mailbox::new(None, "leonwang998@foxmail.com".parse().unwrap()),
            subject: "Welcome to LLM4Free".into(),
            body: "Your verification code is 1234".into(),
        })
        .unwrap();
        let req = Request::builder()
            .version(Version::HTTP_2)
            .method(Method::POST)
            .uri("http://internal/send_email")
            .header(
                CONTENT_TYPE,
                HeaderValue::from_static(APPLICATION_JSON.as_ref()),
            )
            .body(mail.into())
            .unwrap();
        assert_eq!(
            rt.block_on(async { client.request(req).await.unwrap().status() }),
            StatusCode::OK
        );
    }
}
