use base64::DecodeError;
use base64::{prelude::BASE64_STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::string::FromUtf8Error;

/// A `struct` to represent the `user_id` and `password` fields
/// from an _Authorization Basic_ header value
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Credentials {
    pub user_id: String,
    pub password: String,
}

impl Credentials {
    fn new(user_id: &str, password: &str) -> Self {
        Self {
            user_id: user_id.to_string(),
            password: password.to_string(),
        }
    }

    /// Creates a `Credentials` instance from a base64 `String`
    /// which must encode user credentials as `username:password`
    pub fn decode(auth_header_value: &str) -> Result<Self, AuthBasicError> {
        let decoded = BASE64_STANDARD.decode(auth_header_value)?;
        let as_utf8 = String::from_utf8(decoded)?;

        // RFC 2617 provides support for passwords with colons
        if let Some((user_id, password)) = as_utf8.split_once(':') {
            return Ok(Self::new(user_id, password));
        }

        Err(AuthBasicError::InvalidAuthorizationHeader)
    }

    /// Encode a `Credentials` instance into a base64 `String`
    pub fn encode(&self) -> String {
        let credentials = format!("{}:{}", self.user_id, self.password);

        BASE64_STANDARD.encode(credentials.as_bytes())
    }

    /// Creates a `Credentials` instance from an HTTP Authorization header
    /// which schema is a valid `Basic` HTTP Authorization Schema.
    pub fn from_header(auth_header: &str) -> Result<Credentials, AuthBasicError> {
        // check if its a valid basic auth header
        if let Some((auth_type, encoded_credentials)) = auth_header.split_once(' ') {
            if encoded_credentials.contains(' ') {
                // Invalid authorization token received
                return Err(AuthBasicError::InvalidAuthorizationHeader);
            }

            // Check the provided authorization header
            // to be a "Basic" authorization header
            if auth_type.to_lowercase() != "basic" {
                return Err(AuthBasicError::InvalidScheme(auth_type.to_string()));
            }

            let credentials = Credentials::decode(encoded_credentials)?;

            return Ok(credentials);
        }

        Err(AuthBasicError::InvalidAuthorizationHeader)
    }

    /// Creates a HTTP Authorization header value for the basic schema
    /// from the `Credentials` instance
    pub fn as_http_header(&self) -> String {
        let as_base64 = self.encode();

        format!("Basic {}", as_base64)
    }
}

/// Authorization Header Error
#[derive(Debug)]
pub enum AuthBasicError {
    /// The HTTP Authorization header value is invalid
    InvalidAuthorizationHeader,
    /// The HTTP Authorization header contains a valid
    /// value but the scheme is other than `Basic`
    InvalidScheme(String),
    /// The value expected as a base64 encoded `String` is not
    /// encoded correctly
    InvalidBase64Value(String),
    /// The provided binary is not a valid UTF-8 character
    InvalidUtf8Value(String),
}

impl fmt::Display for AuthBasicError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            AuthBasicError::InvalidAuthorizationHeader => write!(
                f,
                "Invalid value provided for the HTTP Authorization header"
            ),
            AuthBasicError::InvalidScheme(scheme) => {
                write!(f, "The scheme provided ({}) is not Basic", scheme)
            }
            AuthBasicError::InvalidBase64Value(message) => {
                write!(f, "The value have an invalid base64 encoding\n{}", message)
            }
            AuthBasicError::InvalidUtf8Value(message) => {
                write!(f, "Invalid UTF-8 Provided\n{}", message)
            }
        }
    }
}

impl From<DecodeError> for AuthBasicError {
    fn from(decode_error: DecodeError) -> Self {
        AuthBasicError::InvalidBase64Value(decode_error.to_string())
    }
}

impl From<FromUtf8Error> for AuthBasicError {
    fn from(utf8_err: FromUtf8Error) -> Self {
        AuthBasicError::InvalidUtf8Value(utf8_err.to_string())
    }
}
