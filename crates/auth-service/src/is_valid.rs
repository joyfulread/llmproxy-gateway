use regex::Regex;
use serde::Deserialize;
use std::fmt::Display;
use std::sync::LazyLock;

static EMAIL_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-zA-Z0-9_.+-]+@[a-zA-Z0-9-]+\.[a-zA-Z0-9-.]+$").unwrap());

pub fn is_valid_email(email: &str) -> bool {
    // Check if the email matches the regex
    EMAIL_REGEX.is_match(email)
}

#[derive(Deserialize)]
pub struct PasswordConfig {
    pub min_len: u8,
    pub max_len: u8,
    pub requires_upper: bool,
    pub requires_lower: bool,
    pub requires_digit: bool,
    pub requires_special: bool,
}

pub enum PasswordError {
    PasswordTooShort(u8),
    PasswordTooLong(u8),
    MissingUppercase,
    MissingLowercase,
    MissingDigit,
    MissingSpecial,
    IllegalCharacter(char),
}

impl Display for PasswordError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PasswordError::PasswordTooShort(min) => {
                write!(f, "Password must be longer than {min}")
            }
            PasswordError::PasswordTooLong(max) => {
                write!(f, "Password must be shorter than {max}")
            }
            PasswordError::MissingUppercase => {
                write!(f, "Password must contain at least one uppercase letter")
            }
            PasswordError::MissingLowercase => {
                write!(f, "Password must contain at least one lowercase letter")
            }
            PasswordError::MissingDigit => write!(f, "Password must contain at least one digit"),
            PasswordError::MissingSpecial => {
                write!(f, "Password must contain at least one special character")
            }
            PasswordError::IllegalCharacter(c) => {
                write!(f, "Password contains illegal characters: `{c}`")
            }
        }
    }
}

/// no whitespace or other illegal characters
pub fn is_valid_pswd(password: &str, config: &PasswordConfig) -> Result<(), PasswordError> {
    if password.len() < config.min_len as usize {
        return Err(PasswordError::PasswordTooShort(config.min_len));
    }
    if password.len() > config.max_len as usize {
        return Err(PasswordError::PasswordTooLong(config.max_len));
    }
    const SPECIAL_CHARS: &str = "!@#$%^&*()-_+=~`[]<>{}|;:,.<>?'/";
    let mut has_upper = false;
    let mut has_lower = false;
    let mut has_digit = false;
    let mut has_special = false;
    for c in password.chars() {
        if c.is_ascii_uppercase() {
            has_upper = true;
        } else if c.is_ascii_lowercase() {
            has_lower = true;
        } else if c.is_ascii_digit() {
            has_digit = true;
        } else if SPECIAL_CHARS.contains(c) {
            has_special = true;
        } else {
            // invalid character
            return Err(PasswordError::IllegalCharacter(c));
        }
    }
    if !has_upper && config.requires_upper {
        return Err(PasswordError::MissingUppercase);
    }
    if !has_lower && config.requires_lower {
        return Err(PasswordError::MissingLowercase);
    }
    if !has_digit && config.requires_digit {
        return Err(PasswordError::MissingDigit);
    }
    if !has_special && config.requires_special {
        return Err(PasswordError::MissingSpecial);
    }
    Ok(())
}
