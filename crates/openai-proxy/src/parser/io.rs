use axum::body::{BodyDataStream, Bytes};
use hyper::body::Buf as _;
use std::{
    io,
    pin::Pin,
    task::{ready, Context, Poll},
};
use tokio::io::{AsyncRead, ReadBuf};
use tokio_stream::Stream as _;

pub struct StreamAsAsyncRead {
    stream: BodyDataStream,
    last: Option<Bytes>,
}

impl StreamAsAsyncRead {
    pub fn new(stream: BodyDataStream) -> Self {
        Self { stream, last: None }
    }
}

impl AsyncRead for StreamAsAsyncRead {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = &mut *self;
        let data = match &mut this.last {
            Some(data) if !data.is_empty() => data,
            last => {
                let Some(next_data) = ready!(Pin::new(&mut this.stream).poll_next(cx)) else {
                    return Poll::Ready(Ok(()));
                };
                let next_data = next_data.map_err(|err| io::Error::other(err))?;
                last.insert(next_data)
            }
        };

        let fill_len = std::cmp::min(buf.remaining(), data.len());
        buf.put_slice(&data[..fill_len]);
        data.advance(fill_len);
        Poll::Ready(Ok(()))
    }
}

pub fn json_parse_error<E: Into<Box<dyn std::error::Error + Send + Sync>>>(e: E) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e)
}
