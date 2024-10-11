use std::io::{self, Read, Seek, SeekFrom};

pub struct ReadSeekWrapper<R: Read> {
    inner: R,
    buffer: Vec<u8>,
    position: usize,
    temp_buf: Vec<u8>, // Reusable buffer for reading
}

const BUF_SIZE: usize = 8 * 1024;

impl<R: Read> ReadSeekWrapper<R> {
    pub fn new(inner: R) -> Self {
        Self {
            inner,
            buffer: Vec::with_capacity(BUF_SIZE),
            position: 0,
            temp_buf: vec![0; BUF_SIZE], // Initial reusable buffer
        }
    }

    pub fn ensure_buffered_up_to(&mut self, target_pos: usize) -> io::Result<()> {
        while self.buffer.len() < target_pos {
            let remaining = target_pos - self.buffer.len();
            let to_read = remaining.min(self.temp_buf.len());

            // Read into the reusable buffer
            let bytes_read = self.inner.read(&mut self.temp_buf[..to_read])?;
            if bytes_read == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "Reached the end of source before reaching the target position.",
                ));
            }
            self.buffer.extend_from_slice(&self.temp_buf[..bytes_read]);
        }
        Ok(())
    }
}

impl<R: Read> Read for ReadSeekWrapper<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.ensure_buffered_up_to(self.position + buf.len())?;

        let bytes_to_read = buf.len().min(self.buffer.len() - self.position);
        buf[..bytes_to_read]
            .copy_from_slice(&self.buffer[self.position..self.position + bytes_to_read]);
        self.position += bytes_to_read;

        Ok(bytes_to_read)
    }
}

impl<R: Read> Seek for ReadSeekWrapper<R> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let new_pos = match pos {
            SeekFrom::Start(offset) => offset as isize,
            SeekFrom::End(offset) => self.buffer.len() as isize + offset as isize,
            SeekFrom::Current(offset) => self.position as isize + offset as isize,
        };

        if new_pos < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Invalid seek: negative position",
            ));
        }

        let target_pos = new_pos as usize;
        if target_pos > self.buffer.len() {
            self.ensure_buffered_up_to(target_pos)?;
        }

        self.position = target_pos;
        Ok(self.position as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn test_reading() {
        let data = b"Hello, world!";
        let cursor = Cursor::new(data.as_ref());
        let mut wrapper = ReadSeekWrapper::new(cursor);

        let mut buffer = vec![0; 5];
        let bytes_read = wrapper.read(&mut buffer).expect("Failed to read data");
        assert_eq!(bytes_read, 5);
        assert_eq!(&buffer, b"Hello");
    }

    #[test]
    fn test_seeking_and_reading() {
        let data = b"Hello, world!";
        let cursor = Cursor::new(data.as_ref());
        let mut wrapper = ReadSeekWrapper::new(cursor);

        // Read first part
        let mut buffer = vec![0; 5];
        let _ = wrapper.read(&mut buffer).expect("Failed to read data");

        // Seek back to start
        wrapper.seek(SeekFrom::Start(0)).expect("Failed to seek");

        // Read again from start
        let mut full_buffer = vec![0; 13];
        let bytes_read = wrapper.read(&mut full_buffer).expect("Failed to read data");
        assert_eq!(bytes_read, 13);
        assert_eq!(&full_buffer, b"Hello, world!");
    }

    #[test]
    fn test_seek_out_of_bounds() {
        let data = b"Hello, world!";
        let cursor = Cursor::new(data.as_ref());
        let mut wrapper = ReadSeekWrapper::new(cursor);

        // Read entire data
        let mut buffer = vec![0; data.len()];
        let _ = wrapper.read(&mut buffer).expect("Failed to read data");

        // Attempt to seek beyond buffered data and expect a proper error
        let result = wrapper.seek(SeekFrom::End(10));
        assert!(result.is_err());

        // Also, verify seeking to a negative position fails
        let result = wrapper.seek(SeekFrom::Current(-50));
        assert!(result.is_err());
    }
}
