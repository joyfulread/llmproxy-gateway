use async_ringbuf::{traits::Split as _, AsyncHeapCons, AsyncHeapProd, AsyncHeapRb};
use bytes::Bytes;
use futures::Stream;
use hyper::body::{Body, Frame};
use std::{
    io,
    pin::Pin,
    task::{ready, Context, Poll},
};
use tokio_util::{
    compat::{Compat, FuturesAsyncReadCompatExt, FuturesAsyncWriteCompatExt},
    io::ReaderStream,
};

const DEFAULT_BUF_SIZE: usize = 64 * 1024;

pub struct RingBody {
    ring: ReaderStream<Compat<AsyncHeapCons<u8>>>,
}

pub type RequestWriter = Compat<AsyncHeapProd<u8>>;

pub fn new_body(capacity: usize) -> (RequestWriter, RingBody) {
    let (prod, cons) = AsyncHeapRb::new(capacity).split();
    (
        prod.compat_write(),
        RingBody {
            ring: ReaderStream::with_capacity(cons.compat(), DEFAULT_BUF_SIZE),
        },
    )
}

impl Default for RingBody {
    fn default() -> Self {
        let (prod, cons) = new_body(1);
        drop(prod);
        cons
    }
}

impl Body for RingBody {
    type Data = Bytes;

    type Error = io::Error;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        let ring = &mut self.get_mut().ring;
        let next_data = ready!(Pin::new(ring).poll_next(cx));
        if let Some(next_data) = next_data {
            let next_data = next_data?;
            Poll::Ready(Some(Ok(Frame::data(next_data))))
        } else {
            Poll::Ready(None)
        }
    }
}

pub fn json_parse_error<E: Into<Box<dyn std::error::Error + Send + Sync>>>(e: E) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e)
}
