use std::io;

#[derive(Debug)]
pub enum Error {
    IoError(io::Error),
    HostNameTooLong,
    DnsLookupError,
    IncompleteHostName,
    HostNameError,
    ConnectionError,
    UnknownError,
    ConnectHandshakeTimeout,
    WrongConnectCode,
}

impl Error {
    pub fn as_i32(&self) -> i32 {
        match self {
            Error::IoError(e) => e.raw_os_error().unwrap_or(-1),
            Error::HostNameTooLong => -401,
            Error::DnsLookupError => -402,
            Error::IncompleteHostName => -403,
            Error::HostNameError => -404,
            Error::ConnectionError => -405,
            Error::ConnectHandshakeTimeout => -406, // local error
            Error::WrongConnectCode => -407,
            Error::UnknownError => -1,
        }
    }
}

impl Error {
    pub fn from_i32(code: i32) -> Self {
        if code > 0 {
            Error::IoError(io::Error::from_raw_os_error(code))
        } else {
            match code {
                -401 => Error::HostNameTooLong,
                -402 => Error::DnsLookupError,
                -403 => Error::IncompleteHostName,
                -404 => Error::HostNameError,
                -405 => Error::ConnectionError,
                -406 => Error::ConnectHandshakeTimeout,
                -407 => Error::WrongConnectCode,
                _ => Error::UnknownError,
            }
        }
    }
}
