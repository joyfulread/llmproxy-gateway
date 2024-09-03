//! Async streaming implementation of [`JsonWriter`]
use itoa::Integer;
use ryu::Float;
use std::pin::Pin;
use std::{fmt::Debug, io::Error as IoError};
use thiserror::Error;
use tokio::io::{AsyncWrite, AsyncWriteExt};

pub(crate) const WRITER_BUF_SIZE: usize = 1024;

/// A JSON writer implementation which writes data to a [`Write`]
///
/// This writer internally buffers data so it is normally not necessary to wrap the provided
/// writer in a [`std::io::BufWriter`].
///
/// The data written to the underlying writer will be valid UTF-8 data if the JSON document
/// is finished properly by calling [`JsonWriter::finish_document`]. No leading byte order mark (BOM)
/// is written.
///
/// If the underlying writer returns an error of kind [`ErrorKind::Interrupted`], this
/// JSON writer will keep retrying to write the data.
pub struct AsyncJsonStreamWriter<W> {
    // When adding more fields to this struct, adjust the Debug implementation below, if necessary
    writer: W,
    buf: [u8; WRITER_BUF_SIZE],
    /// Index (starting at 0) within [`buf`](Self::buf) where to write next,
    /// respectively how many bytes have already been written to the buffer
    buf_write_pos: usize,
    /// Whether the current array or object is empty, or at top-level whether
    /// at least one value has been written already
    is_empty: bool,
    expects_member_name: bool,
    stack: Vec<StackValue>,
    is_string_value_writer_active: bool,
}

#[derive(PartialEq)]
enum StackValue {
    Array,
    Object,
}

// Implementation with public constructor methods
impl<W: AsyncWrite + Unpin> AsyncJsonStreamWriter<W> {
    pub fn new(writer: W) -> Self {
        Self {
            writer,
            buf: [0_u8; WRITER_BUF_SIZE],
            buf_write_pos: 0,
            is_empty: true,
            expects_member_name: false,
            stack: Vec::with_capacity(16),
            is_string_value_writer_active: false,
        }
    }

    /// Unwrap the inner writer.
    pub fn into_inner(self) -> W {
        self.writer
    }

    pub fn expects_member_name(&self) -> bool {
        self.expects_member_name
    }
}

// Implementation with low level byte writing methods
impl<W: AsyncWrite + Unpin> AsyncJsonStreamWriter<W> {
    async fn write_bytes(&mut self, bytes: &[u8]) -> Result<(), IoError> {
        let mut pos = 0;
        while pos < bytes.len() {
            let copied_count = (self.buf.len() - self.buf_write_pos).min(bytes.len() - pos);
            self.buf[self.buf_write_pos..(self.buf_write_pos + copied_count)]
                .copy_from_slice(&bytes[pos..(pos + copied_count)]);
            self.buf_write_pos += copied_count;
            pos += copied_count;

            if self.buf_write_pos >= self.buf.len() {
                // write_all retries on `ErrorKind::Interrupted`, as desired
                Pin::new(&mut self.writer).write_all(&self.buf).await?;
                self.buf_write_pos = 0;
            }
        }

        Ok(())
    }

    async fn flush(&mut self) -> Result<(), IoError> {
        // write_all retries on `ErrorKind::Interrupted`, as desired
        self.writer
            .write_all(&self.buf[0..self.buf_write_pos])
            .await?;
        self.buf_write_pos = 0;
        self.writer.flush().await
    }
}

// Implementation with JSON structure state inspection methods, and general value methods
impl<W: AsyncWrite + Unpin> AsyncJsonStreamWriter<W> {
    fn is_in_array(&self) -> bool {
        self.stack.last().map_or(false, |v| v == &StackValue::Array)
    }

    fn is_in_object(&self) -> bool {
        self.stack
            .last()
            .map_or(false, |v| v == &StackValue::Object)
    }

    async fn before_container_element(&mut self) -> Result<(), IoError> {
        if !self.is_empty {
            self.write_bytes(b",").await?;
        }
        Ok(())
    }

    async fn before_value(&mut self) -> Result<(), IoError> {
        if self.is_string_value_writer_active {
            panic!("Incorrect writer usage: Cannot finish document when string value writer is still active");
        }
        if self.expects_member_name {
            panic!("Incorrect writer usage: Cannot write value when name is expected");
        }

        let is_behind_top_level = !self.is_empty && self.stack.is_empty();
        if is_behind_top_level {
            panic!("Incorrect writer usage: Cannot write multiple top-level values");
        } else if self.is_in_array() {
            self.before_container_element().await?;
        }
        self.is_empty = false;

        if self.is_in_object() {
            // After this value a name will be expected
            self.expects_member_name = true;
        }

        Ok(())
    }

    async fn on_container_end(&mut self) -> Result<(), IoError> {
        self.stack.pop();

        // Enclosing container is not empty since this method call here is processing its child
        self.is_empty = false;

        // If after pop() call above currently in object, then expecting a member name
        self.expects_member_name = self.is_in_object();
        Ok(())
    }
}

// Implementation with string writing methods
impl<W: AsyncWrite + Unpin> AsyncJsonStreamWriter<W> {
    async fn write_string_value(&mut self, value: &str) -> Result<(), IoError> {
        self.write_bytes(b"\"").await?;
        self.write_bytes(value.as_bytes()).await?;
        self.write_bytes(b"\"").await
    }
}

impl<W: AsyncWrite + Unpin + Send> AsyncJsonStreamWriter<W> {
    pub async fn begin_object(&mut self) -> Result<(), IoError> {
        self.before_value().await?;
        self.stack.push(StackValue::Object);
        self.is_empty = true;
        self.expects_member_name = true;
        self.write_bytes(b"{").await
    }

    pub async fn name(&mut self, name: &str) -> Result<(), IoError> {
        if !self.expects_member_name {
            panic!("Incorrect writer usage: Cannot write name when name is not expected");
        }
        if self.is_string_value_writer_active {
            panic!("Incorrect writer usage: Cannot finish document when string value writer is still active");
        }
        self.before_container_element().await?;
        self.write_string_value(name).await?;
        self.write_bytes(b":").await?;
        self.expects_member_name = false;

        Ok(())
    }

    pub async fn end_object(&mut self) -> Result<(), IoError> {
        if !self.is_in_object() {
            panic!("Incorrect writer usage: Cannot end object when not inside object");
        }
        if self.is_string_value_writer_active {
            panic!("Incorrect writer usage: Cannot end object when string value writer is still active");
        }
        if !self.expects_member_name {
            panic!("Incorrect writer usage: Cannot end object when member value is expected");
        }
        self.on_container_end().await?;
        self.write_bytes(b"}").await
    }

    pub async fn begin_array(&mut self) -> Result<(), IoError> {
        self.before_value().await?;
        self.stack.push(StackValue::Array);
        self.is_empty = true;

        // Clear this because it is only relevant for objects; will be restored when entering parent object (if any) again
        self.expects_member_name = false;

        self.write_bytes(b"[").await
    }

    pub async fn end_array(&mut self) -> Result<(), IoError> {
        if !self.is_in_array() {
            panic!("Incorrect writer usage: Cannot end array when not inside array");
        }
        if self.is_string_value_writer_active {
            panic!(
                "Incorrect writer usage: Cannot end array when string value writer is still active"
            );
        }
        self.on_container_end().await?;
        self.write_bytes(b"]").await
    }

    pub async fn bool_value(&mut self, value: bool) -> Result<(), IoError> {
        self.before_value().await?;
        self.write_bytes(if value { b"true" } else { b"false" })
            .await
    }

    pub async fn string_value(&mut self, value: &str) -> Result<(), IoError> {
        self.before_value().await?;
        self.write_string_value(value).await
    }

    pub async fn null_value(&mut self) -> Result<(), IoError> {
        self.before_value().await?;
        self.write_bytes(b"null").await
    }

    pub async fn number_value<N: Integer>(&mut self, value: N) -> Result<(), IoError> {
        let mut buffer = itoa::Buffer::new();
        let number_str = buffer.format(value);
        self.before_value().await?;
        self.write_bytes(number_str.as_bytes()).await
    }

    pub async fn fp_number_value<N: Float + Send>(
        &mut self,
        value: N,
    ) -> Result<(), JsonNumberError> {
        let mut buffer = ryu::Buffer::new();
        let number_str = buffer.format(value);
        self.before_value().await?;
        self.write_bytes(number_str.as_bytes())
            .await
            .map_err(JsonNumberError::IoError)
    }

    pub async fn finish_document(mut self) -> Result<(), IoError> {
        if self.is_string_value_writer_active {
            panic!("Incorrect writer usage: Cannot finish document when string value writer is still active");
        }
        if self.expects_member_name {
            panic!("Incorrect writer usage: Cannot finish document when member name is expected");
        }
        if self.stack.is_empty() {
            if self.is_empty {
                panic!("Incorrect writer usage: Cannot finish document when no value has been written yet");
            }
        } else {
            panic!("Incorrect writer usage: Cannot finish document when top-level value is not finished");
        }
        self.flush().await
    }

    pub async fn start_string_value_writer(&mut self) -> Result<(), IoError> {
        self.before_value().await?;
        self.write_bytes(b"\"").await?;
        self.is_string_value_writer_active = true;
        Ok(())
    }

    pub async fn write_string_value_writer(&mut self, buf: &[u8]) -> std::io::Result<()> {
        if !self.is_string_value_writer_active {
            panic!("string value writer not active, wrong API usage");
        };
        if buf.is_empty() {
            return Ok(());
        }
        self.write_bytes(buf).await?;
        Ok(())
    }

    pub async fn finish_string_value_writer(&mut self) -> Result<(), IoError> {
        if !self.is_string_value_writer_active {
            panic!("string value writer not active, wrong API usage");
        };
        self.write_bytes(b"\"").await?;
        self.is_string_value_writer_active = false;
        Ok(())
    }
}

/// Error which occurred while writing a JSON number
#[derive(Error, Debug)]
pub enum JsonNumberError {
    /// The number is not a valid JSON number
    ///
    /// The data of this enum variant is a message explaining why the number is not valid.
    #[error("{0}")]
    InvalidNumber(String),
    /// An IO error occurred while writing the number
    #[error("IO error: {0}")]
    IoError(#[from] IoError),
}

impl<W> Debug for AsyncJsonStreamWriter<W> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AsyncJsonStreamWriter")
    }
}
