use client::ProxyClient;
use hyper::{
    body::{Body, Incoming},
    Request, Response,
};
use hyper_util::client::legacy::Error;
use std::future::Future;

pub mod client;
pub mod defaults;
pub mod error;
pub mod quic;
pub mod server;

pub const SUCCESS: i32 = 0;
pub const PING: u8 = 0;
pub const HOST_NAME_MAX: usize = 253;

pub trait HttpClient<B>: Send + Sync + 'static {
    fn request(
        &self,
        req: Request<B>,
    ) -> impl Future<Output = Result<Response<Incoming>, Error>> + Send;
}

impl<B> HttpClient<B> for ProxyClient<B>
where
    B: Body + Send + 'static + Unpin,
    B::Data: Send,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    async fn request(&self, req: Request<B>) -> Result<Response<Incoming>, Error> {
        ProxyClient::request(self, req).await
    }
}
