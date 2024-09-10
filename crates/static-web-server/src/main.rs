use std::sync::LazyLock;

use clap::Parser as _;
use h2c_server::{run_server_h2c, ServerConfig};
use opts::{Config, Opts};
use tower_http::services::{ServeDir, ServeFile};

mod opts;

pub static CONF: LazyLock<Config> = LazyLock::new(|| {
    let opts = Opts::parse();
    let conf_file = std::fs::read(opts.config_file).unwrap();
    serde_yml::from_slice(&conf_file).unwrap()
});

fn main() -> std::io::Result<()> {
    env_logger::init();

    // init runtime
    let rt = tokio::init_runtime(CONF.workers).expect("failed to start runtime");

    rt.block_on(async move {
        let app = axum::Router::new().nest_service(
            "/",
            ServeDir::new(&CONF.root)
                .precompressed_br()
                .precompressed_gzip()
                .append_index_html_on_directories(CONF.append_index_html_on_directories)
                .not_found_service(
                    ServeFile::new_with_mime(&CONF.fallback, &mime::TEXT_HTML_UTF_8)
                        .precompressed_br()
                        .precompressed_gzip(),
                ),
        );
        run_server_h2c(&app, &CONF.bind, ServerConfig::default()).await
    })
}
