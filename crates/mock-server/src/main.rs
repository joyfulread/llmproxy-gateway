use actix_web::{
    get,
    http::header::{HeaderValue, AUTHORIZATION},
    post, route, web, App, HttpRequest, HttpResponse, HttpServer,
};
use gateway::SocketAddrConfig;
use regex::Regex;
use serde::Deserialize;
use std::{
    collections::HashMap,
    env::args,
    fmt::Display,
    sync::{atomic::AtomicU64, LazyLock, Mutex},
};

static EMAIL_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-zA-Z0-9_.+-]+@[a-zA-Z0-9-]+\.[a-zA-Z0-9-.]+$").unwrap());

#[derive(Default)]
struct AppState {
    request_count: AtomicU64,
    user_count: AtomicU64,
    mock_accounts: Mutex<HashMap<String, (String, u64)>>,
}

impl AppState {
    fn inc(&self) -> u64 {
        self.request_count
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    }
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    env_logger::init();
    // pass address
    let args = args().collect::<Vec<_>>();
    if args.len() != 2 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("Usage: {} <address>", args[0]),
        ));
    }

    let addr = SocketAddrConfig::try_from(args[1].as_str())
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;

    let data = web::Data::new(AppState::default());
    let server = HttpServer::new(move || {
        App::new()
            .app_data(data.clone())
            .service(signup)
            .service(signin)
            .service(root)
            .service(api)
            .service(refresh)
            .service(health)
    })
    .workers(1);

    match addr.0 {
        gateway::SocketAddr::Inet(addr) => server.bind_auto_h2c(addr)?.run().await,
        gateway::SocketAddr::Unix(addr) => {
            let sock_addr = addr.as_pathname().map_or_else(
                || {
                    Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "unix socks address should have path name",
                    ))
                },
                Ok,
            )?;
            // if parent directory does not exist, create it
            if let Some(parent) = sock_addr.parent() {
                std::fs::create_dir_all(parent)?;
            }
            server.bind_uds(sock_addr)?.run().await
        }
    }
}

#[route(
    "/",
    method = "GET",
    method = "POST",
    method = "PUT",
    method = "PATCH",
    method = "DELETE",
    method = "TRACE"
)]
async fn root(state: web::Data<AppState>) -> HttpResponse {
    HttpResponse::Ok().body(state.inc().to_string())
}

#[route(
    "/api",
    method = "GET",
    method = "POST",
    method = "PUT",
    method = "PATCH",
    method = "DELETE",
    method = "TRACE"
)]
async fn api(state: web::Data<AppState>, req: HttpRequest) -> HttpResponse {
    let mut response = HttpResponse::Ok().body(state.inc().to_string());

    if let Some(auth) = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|header| header.to_str().ok())
    {
        response
            .headers_mut()
            .insert(AUTHORIZATION, HeaderValue::from_str(auth).unwrap());
    } else {
        response.headers_mut().remove(AUTHORIZATION);
    }
    response
}

#[post("/refresh")]
async fn refresh(req: HttpRequest) -> HttpResponse {
    let mut response = HttpResponse::Ok().body("");

    if let Some(auth) = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|header| header.to_str().ok())
    {
        response
            .headers_mut()
            .insert(AUTHORIZATION, HeaderValue::from_str(auth).unwrap());
    } else {
        response.headers_mut().remove(AUTHORIZATION);
    }
    response
}

fn is_valid_email(email: &str) -> bool {
    // Check if the email matches the regex
    EMAIL_REGEX.is_match(email)
}

#[derive(Deserialize)]
pub struct AccountBodyOwned {
    pub email: String,
    pub password: String,
}

enum PasswordError {
    InvalidLength,
    MissingUppercase,
    MissingLowercase,
    MissingDigit,
    MissingSpecial,
    IllegalCharacter,
}

impl Display for PasswordError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PasswordError::InvalidLength => {
                write!(f, "Password must be between 8 and 64 characters")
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
            PasswordError::IllegalCharacter => write!(f, "Password contains illegal characters"),
        }
    }
}

/// at least one uppercase letter
/// at least one lowercase letter
/// at least one digit
/// at least one special character "!@#$%^&*()-_+=~`[]{}|;:,.<>?"
/// at most 64 characters
/// at least 8 characters
/// no whitespace or other illegal characters
fn is_valid_pswd(password: &str) -> Result<(), PasswordError> {
    // length between 8 and 64
    if password.len() < 8 || password.len() > 64 {
        return Err(PasswordError::InvalidLength);
    }
    const SPECIAL_CHARS: &str = "!@#$%^&*()-_+=~`[]{}|;:,.<>?";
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
            return Err(PasswordError::IllegalCharacter);
        }
    }
    if !has_upper {
        return Err(PasswordError::MissingUppercase);
    }
    if !has_lower {
        return Err(PasswordError::MissingLowercase);
    }
    if !has_digit {
        return Err(PasswordError::MissingDigit);
    }
    if !has_special {
        return Err(PasswordError::MissingSpecial);
    }
    Ok(())
}

#[post("/signup")]
async fn signup(state: web::Data<AppState>, account: web::Json<AccountBodyOwned>) -> HttpResponse {
    let account = account.0;
    if !is_valid_email(&account.email) {
        return HttpResponse::UnprocessableEntity().body("invalid email");
    }

    if let Err(e) = is_valid_pswd(&account.password) {
        return HttpResponse::UnprocessableEntity().body(format!("invalid password: {e}"));
    }

    match state.mock_accounts.lock().unwrap().entry(account.email) {
        std::collections::hash_map::Entry::Occupied(_) => {
            HttpResponse::UnprocessableEntity().body(format!("account exists"))
        }
        std::collections::hash_map::Entry::Vacant(slot) => {
            let user_id = state
                .user_count
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            slot.insert((account.password, user_id));
            HttpResponse::Ok().body(user_id.to_string())
        }
    }
}

#[post("/signin")]
async fn signin(state: web::Data<AppState>, account: web::Json<AccountBodyOwned>) -> HttpResponse {
    match state.mock_accounts.lock().unwrap().get(&account.email) {
        Some((password, id)) => {
            if password == &account.password {
                HttpResponse::Ok().body(id.to_string())
            } else {
                HttpResponse::Unauthorized().body("")
            }
        }
        None => HttpResponse::Unauthorized().body(""),
    }
}

#[get("/_health")]
async fn health() -> HttpResponse {
    HttpResponse::Ok().body("")
}
