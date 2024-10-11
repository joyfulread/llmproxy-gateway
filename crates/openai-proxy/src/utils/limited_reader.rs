use std::io::{self, Read};

// Define a custom error type
#[derive(Debug)]
pub struct LimitReachedError;

impl std::fmt::Display for LimitReachedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Read limit reached")
    }
}

impl std::error::Error for LimitReachedError {}

pub struct LimitedReader<R> {
    inner: R,
    limit: usize,
}

impl<R: Read> LimitedReader<R> {
    pub fn new(inner: R, limit: usize) -> Self {
        LimitedReader { inner, limit }
    }
}

impl<R: Read> Read for LimitedReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.limit == 0 {
            return Err(io::Error::new(io::ErrorKind::Other, LimitReachedError));
        }

        // Determine the number of bytes to read, respecting the limit
        let to_read = std::cmp::min(buf.len(), self.limit);

        // Read from the inner reader
        match self.inner.read(&mut buf[..to_read]) {
            Ok(n) => {
                self.limit -= n; // Decrease the limit by the number of bytes read
                Ok(n)
            }
            err => err, // Propagate errors
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{self, Cursor, Read};

    #[test]
    fn test_read_within_limit() {
        let data = b"hello world";
        let cursor = Cursor::new(data);
        let mut reader = LimitedReader::new(cursor, 5);

        let mut buffer = [0; 5];
        let bytes_read = reader.read(&mut buffer).expect("Read should succeed");
        assert_eq!(bytes_read, 5);
        assert_eq!(&buffer, b"hello");
    }

    #[test]
    fn test_read_exceeding_limit() {
        let data = b"hello world";
        let cursor = Cursor::new(data);
        let mut reader = LimitedReader::new(cursor, 5);

        let mut buffer = [0; 10];

        // First read should succeed with limit
        let bytes_read_first = reader.read(&mut buffer).expect("First read should succeed");
        assert_eq!(bytes_read_first, 5);
        assert_eq!(&buffer[..5], b"hello");

        // Second read should fail due to limit
        let bytes_read_second = reader.read(&mut buffer);
        assert!(
            matches!(bytes_read_second, Err(ref e) if e.get_ref().unwrap().is::<LimitReachedError>())
        );
    }

    #[test]
    fn test_zero_limit() {
        let data = b"hello world";
        let cursor = Cursor::new(data);
        let mut reader = LimitedReader::new(cursor, 0);

        let mut buffer = [0; 5];
        let result = reader.read(&mut buffer);
        assert!(matches!(result, Err(ref e) if e.get_ref().unwrap().is::<LimitReachedError>()));
    }

    #[test]
    fn test_read_partially_until_limit() {
        let data = b"hello world";
        let cursor = Cursor::new(data);
        let mut reader = LimitedReader::new(cursor, 7);

        let mut buffer = [0; 4];
        let mut total_bytes = 0;

        loop {
            match reader.read(&mut buffer) {
                Ok(0) => break, // No more data to read
                Ok(n) => total_bytes += n,
                Err(ref e)
                    if e.kind() == io::ErrorKind::Other
                        && e.get_ref().unwrap().is::<LimitReachedError>() =>
                {
                    break
                }
                Err(_) => panic!("Unexpected error while reading"),
            }
        }

        // Check that total bytes read matches the limit
        assert_eq!(total_bytes, 7);
    }
}
