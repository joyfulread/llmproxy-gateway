use actix_web::{
    get,
    http::header::{HeaderValue, AUTHORIZATION},
    post, route, web, App, HttpRequest, HttpResponse, HttpServer,
};
use gateway::SocketAddrConfig;
use std::{
    env::args,
    sync::{atomic::AtomicU64, Arc},
};

#[derive(Default, Clone)]
struct AppState {
    request_count: Arc<AtomicU64>,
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

    let server = HttpServer::new(|| {
        App::new()
            .app_data(web::Data::new(AppState::default()))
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

#[get("/_health")]
async fn health() -> HttpResponse {
    HttpResponse::Ok().body("")
}
