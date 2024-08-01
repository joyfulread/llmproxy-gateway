use jsonwebtoken as jwt;
use pyo3::{create_exception, exceptions::PyException, prelude::*};

/// A class representing the claims for a user ID in a JWT.
#[pyclass]
struct UserIdClaims(auth::UserIdClaims);

#[pymethods]
impl UserIdClaims {
    /// Gets the subject (`sub`) claim in the JWT.
    #[getter]
    fn get_sub(&self) -> u64 {
        self.0.sub
    }

    /// Gets the expiration (`exp`) claim in the JWT.
    #[getter]
    fn get_exp(&self) -> u64 {
        self.0.exp
    }

    /// Provides a string representation of the UserIdClaims for debugging.
    fn __repr__(&self) -> String {
        format!(
            "UserIdClaims(sub={}, exp={})",
            self.get_sub(),
            self.get_exp()
        )
    }

    /// Provides a user-friendly string representation of the UserIdClaims.
    fn __str__(&self) -> String {
        format!(
            "UserIdClaims with sub: {} and exp: {}",
            self.get_sub(),
            self.get_exp()
        )
    }
}

/// A class for handling the decoding key for JWTs.
#[pyclass]
struct DecodingKey {
    key: jwt::DecodingKey,
    path: String,
}

#[pymethods]
impl DecodingKey {
    /// Creates a new DecodingKey object.
    ///
    /// Arguments:
    ///     path (str): The file path to load the decoding key from.
    ///
    /// Returns:
    ///     DecodingKey: A new DecodingKey object.
    #[new]
    #[pyo3(signature = (path))]
    fn new(path: &str) -> PyResult<Self> {
        let key = auth::load_decoding_key(path).map_err(KeyLoadException::new_err)?;
        Ok(Self {
            key,
            path: path.to_string(),
        })
    }

    /// Decodes a JWT and extracts the user ID claims.
    ///
    /// Arguments:
    ///     token (str): The JWT to decode.
    ///
    /// Returns:
    ///     Optional[UserIdClaims]: The claims of the user ID, or None if decoding fails.
    fn decode_user_id(&self, token: &str) -> Option<UserIdClaims> {
        auth::decode_claims(token, &self.key).map(UserIdClaims)
    }

    /// Provides a string representation of the DecodingKey for debugging.
    fn __repr__(&self) -> String {
        format!("DecodingKey(path={})", self.path)
    }

    /// Provides a user-friendly string representation of the DecodingKey.
    fn __str__(&self) -> String {
        format!("DecodingKey with path: {}", self.path)
    }
}

/// A class for handling the encoding key for JWTs.
#[pyclass]
struct EncodingKey {
    key: jwt::EncodingKey,
    path: String,
}

#[pymethods]
impl EncodingKey {
    /// Creates a new EncodingKey object.
    ///
    /// Arguments:
    ///     path (str): The file path to load the encoding key from.
    ///
    /// Returns:
    ///     EncodingKey: A new EncodingKey object.
    #[new]
    #[pyo3(signature = (path))]
    fn new(path: &str) -> PyResult<Self> {
        let key = auth::load_encoding_key(path).map_err(KeyLoadException::new_err)?;
        Ok(Self {
            key,
            path: path.to_string(),
        })
    }

    /// Encodes a user ID and generates a JWT.
    ///
    /// Arguments:
    ///     sub (int): The subject (user ID) to encode in the JWT.
    ///     valid_for (int): The number of seconds for which the token is valid.
    ///
    /// Returns:
    ///     str: The generated JWT.
    ///
    /// Raises:
    ///     EncodeException: If encoding the JWT fails.
    fn encode_user_id(&self, sub: u64, valid_for: u64) -> PyResult<String> {
        let exp = jwt::get_current_timestamp() + valid_for;
        let claims = auth::UserIdClaims { sub, exp };
        let token = auth::encode_claims(&claims, &self.key)
            .map_err(|e| EncodeException::new_err(e.to_string()))?;
        Ok(token)
    }

    /// Provides a string representation of the EncodingKey for debugging.
    fn __repr__(&self) -> String {
        format!("EncodingKey(path={})", self.path)
    }

    /// Provides a user-friendly string representation of the EncodingKey.
    fn __str__(&self) -> String {
        format!("EncodingKey with path: {}", self.path)
    }
}

// Custom exceptions
create_exception!(
    auth_py,
    KeyLoadException,
    PyException,
    "Raised when failed to read key."
);

create_exception!(
    auth_py,
    EncodeException,
    PyException,
    "Raised when failed to encode key (should never happend in theory)."
);

/// The auth_py module for handling JWT encoding and decoding.
#[pymodule]
fn auth_py(py: Python, m: &Bound<PyModule>) -> PyResult<()> {
    m.add_class::<UserIdClaims>()?;
    m.add_class::<DecodingKey>()?;
    m.add_class::<EncodingKey>()?;
    m.add("KeyLoadException", py.get_type_bound::<KeyLoadException>())?;
    m.add("EncodeException", py.get_type_bound::<EncodeException>())?;
    Ok(())
}
