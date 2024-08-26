use client::ProxyClient;
use hyper::{
    body::{Body, Incoming},
    Request, Response, Uri,
};
use hyper_util::client::legacy::{Client, Error};
use std::future::Future;

pub mod client;
pub mod defaults;
pub mod error;
pub mod quic;
pub mod server;

pub const SUCCESS: i32 = 0;
pub const HOST_NAME_MAX: usize = 253;

#[repr(u8)]
pub enum ConnectCode {
    Connect = CONNECT,
    Ping = PING,
}
pub const CONNECT: u8 = 0;
pub const PING: u8 = 1;

pub trait HttpClient<B>: Send + Sync + 'static {
    fn request(
        &self,
        req: Request<B>,
    ) -> impl Future<Output = Result<Response<Incoming>, Error>> + Send;

    fn get(&self, uri: Uri) -> impl Future<Output = Result<Response<Incoming>, Error>> + Send
    where
        B: Default;
}

impl<B> HttpClient<B> for ProxyClient<B>
where
    B: Body + Send + 'static + Unpin + Default,
    B::Data: Send,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    async fn request(&self, req: Request<B>) -> Result<Response<Incoming>, Error> {
        Client::request(&self.inner, req).await
    }

    async fn get(&self, uri: Uri) -> Result<Response<Incoming>, Error> {
        Client::get(&self.inner, uri).await
    }
}
