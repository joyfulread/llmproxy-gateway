use gateway::ProxyServices;
use std::{fs, path::Path};

#[test]
fn parse_valid_configuration() {
    let config_path = Path::new("configs/proxy_conf_template.yaml");
    let result = ProxyServices::load(config_path);
    result.unwrap();
}

#[test]
fn invalid_file_path_should_error() {
    let config_path = Path::new("invalid/path/to/config.yaml");
    let result = ProxyServices::load(config_path);
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("error reading proxy config"));
}

fn load_invalid_config(file_name: &str, yaml: &str) -> Result<ProxyServices, String> {
    let file_name = format!("tests/invalid_configs/{}", file_name);
    let path = Path::new(&file_name);
    fs::write(path, yaml).unwrap();
    ProxyServices::load(path)
}

#[test]
fn malformed_yaml_should_error() {
    let yaml = r#"
version: 1
services:
  main:
    hosts:
      example.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem
        endpoints:
        - path: "/"
          backend: "example_root_backend"
          methods_allowed:
            - "GET"
            - "POST"
          ip_rate_limit:
            limit: 10
          user_id_rate_limit:
            limit: 15
          is_public: true
"#;
    let result = load_invalid_config("malformed_yaml_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("error parsing proxy config"));
}

#[test]
fn invalid_rate_limit_ip_zero() {
    let yaml = r#"
version: 1
services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      example.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/"
            backend: "example_backend"
            methods_allowed: ["GET"]
            ip_rate_limit:
              limit: 0
backends:
  example_backend:
    up_streams:
      - addr: "127.0.0.1:8001"
"#;
    let result = load_invalid_config("invalid_ip_limit_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result
        .unwrap_err()
        .contains("rate limit config should be positive"));
}

#[test]
fn invalid_rate_limit_user_id_zero() {
    let yaml = r#"
version: 1

services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      example.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/"
            backend: "example_backend"
            methods_allowed: ["GET"]
            user_id_rate_limit:
              limit: 0
backends:
  example_backend:
    up_streams:
      - addr: "127.0.0.1:8001"
"#;
    let result = load_invalid_config("invalid_user_id_limit_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result
        .unwrap_err()
        .contains("rate limit config should be positive"));
}

#[test]
fn empty_hosts() {
    let yaml = r#"
version: 1

services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts: {}
backends:
  example_backend:
    up_streams:
      - addr: "127.0.0.1:8001"
"#;
    let result = load_invalid_config("empty_hosts_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("No hosts defined"));
}

#[test]
fn missing_required_fields_version() {
    let yaml = r#"
services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      example.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/"
            backend: "example_backend"
            methods_allowed: ["GET"]
backends:
  example_backend:
    up_streams:
      - addr: "127.0.0.1:8001"
"#;
    let result = load_invalid_config("missing_version_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("missing field `version`"));
}

#[test]
fn missing_required_fields_listen() {
    let yaml = r#"
version: 1
services:
  main:
    hosts:
      example.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/"
            backend: "example_backend"
            methods_allowed: ["GET"]
backends:
  example_backend:
    up_streams:
      - addr: "127.0.0.1:8001"
"#;
    let result = load_invalid_config("missing_listen_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("missing field `listen`"));
}

#[test]
fn undefined_backend() {
    let yaml = r#"
version: 1

services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      example.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/"
            backend: "undefined_backend"
            methods_allowed: ["GET"]
backends:
  example_backend:
    up_streams:
      - addr: "127.0.0.1:8001"
"#;
    let result = load_invalid_config("undefined_backend_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result
        .unwrap_err()
        .contains("backend id `undefined_backend` not found"));
}

#[test]
fn endpoint_with_scheme() {
    let yaml = r#"
version: 1

services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      example.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "https://bad_scheme"
            backend: "example_backend"
            methods_allowed: ["GET"]
backends:
  example_backend:
    up_streams:
      - addr: "127.0.0.1:8001"
"#;
    let result = load_invalid_config("endpoint_scheme_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result
        .unwrap_err()
        .contains("endpoint should not contain scheme"));
}

#[test]
fn endpoint_with_query() {
    let yaml = r#"
version: 1
services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      example.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/path?query=foo"
            backend: "example_backend"
            methods_allowed: ["GET"]
backends:
  example_backend:
    up_streams:
      - addr: "127.0.0.1:8001"
"#;
    let result = load_invalid_config("endpoint_query_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result
        .unwrap_err()
        .contains("endpoint should not contain query"));
}

#[test]
fn empty_backend_list() {
    let yaml = r#"
version: 1
services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      example.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/"
            backend: "example_backend"
            methods_allowed: ["GET"]
backends:
  example_backend:
    up_streams: []
"#;
    let result = load_invalid_config("empty_backend_list_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("no upstreams specified"));
}

#[test]
fn tls_bad_cert_path() {
    let yaml = r#"
version: 1

services:
  main:
    listen:
      addr: "127.0.0.1:8443"
      cert_path: "tests/invalid_configs/bad_cert.pem"
      key_path: "tests/invalid_configs/bad_key.pem"
    hosts:
      example.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/"
            backend: "example_backend"
            methods_allowed: ["GET"]
backends:
  example_backend:
    up_streams:
      - addr: "127.0.0.1:8001"
"#;
    let result = load_invalid_config("tls_bad_cert_path_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("Error loading tls settings"));
}

#[test]
fn malformed_prometheus() {
    let yaml = r#"
version: 1

services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      example.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/"
            backend: "example_backend"
            methods_allowed: ["GET"]
backends:
  example_backend:
    up_streams:
      - addr: "127.0.0.1:8001"
prometheus: "://bad_address"
"#;
    let result = load_invalid_config("malformed_prometheus_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result
        .unwrap_err()
        .contains("invalid socket address syntax"));
}

#[test]
fn missing_method_allowed() {
    let yaml = r#"
version: 1
services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      example.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/"
            backend: "example_backend"
backends:
  example_backend:
    up_streams:
      - addr: "127.0.0.1:8001"
"#;
    let result = load_invalid_config("missing_method_allowed_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result
        .unwrap_err()
        .contains("missing field `methods_allowed`"));
}

#[test]
fn invalid_sentry_dsn() {
    let yaml = r#"
version: 1

services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      example.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/"
            backend: "example_backend"
            methods_allowed: ["GET"]
backends:
  example_backend:
    up_streams:
      - addr: "127.0.0.1:8001"
sentry: "http://invalid_sentry_dsn"
"#;
    let result = load_invalid_config("invalid_sentry_dsn_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result
        .unwrap_err()
        .contains("Sentry uri should be `https://`"));
}

#[test]
fn host_with_scheme() {
    let yaml = r#"
version: 1
services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      "https://example.com":
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/"
            backend: "example_backend"
            methods_allowed: ["GET"]
    backends:
    example_backend:
        up_streams:
        - addr: "127.0.0.1:8001"
"#;
    let result = load_invalid_config("host_with_scheme_temp.yaml", yaml);
    assert!(result
        .unwrap_err()
        .contains("host should not contain schema"));
}

#[test]
fn missing_jwt_private_endpoint() {
    let yaml = r#"
version: 1

services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      "example.com":
        endpoints:
          - path: "/"
            backend: "example_backend"
            methods_allowed: ["GET"]
backends:
  example_backend:
    up_streams:
      - addr: "127.0.0.1:8001"
"#;
    let result = load_invalid_config("missing_jwt_private_endpoint_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result
        .unwrap_err()
        .contains("endpoint `/` is private but jwt key is missing"));
}

#[test]
fn host_with_path() {
    let yaml = r#"
version: 1

services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      "example.com/path":
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/"
            backend: "example_backend"
            methods_allowed: ["GET"]
backends:
  example_backend:
    up_streams:
      - addr: "127.0.0.1:8001"
"#;
    let result = load_invalid_config("host_with_path_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("invalid host format"));
}

#[test]
fn missing_required_fields_backends() {
    let yaml = r#"
version: 1

services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      example.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/"
            backend: "example_backend"
            methods_allowed: ["GET"]
backends: {}
"#;
    let result = load_invalid_config("missing_required_fields_backends_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("No backend defined"));
}

#[test]
fn empty_upstreams_list_with_health_check() {
    let yaml = r#"
version: 1

services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      example.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/"
            backend: "example_backend"
            methods_allowed: ["GET"]
backends:
  example_backend:
    up_streams: []
"#;
    let result = load_invalid_config("empty_upstreams_list_with_health_check_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("no upstreams specified"));
}

#[test]
fn sentry_uri_invalid_uri_format() {
    let yaml = r#"
version: 1

services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      example.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/"
            backend: "example_backend"
            methods_allowed: ["GET"]
backends:
  example_backend:
    up_streams:
      - addr: "127.0.0.1:8001"
sentry: "ftp://invalid@sentry.io/1234"
"#;
    let result = load_invalid_config("sentry_uri_invalid_uri_format_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result
        .unwrap_err()
        .contains("Sentry uri should be `https://`"));
}
#[test]
fn invalid_upstream_address_format() {
    let yaml = r#"
version: 1

services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      example.com:
        jwt_public_key: "../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/"
            backend: "example_backend"
            methods_allowed: ["GET"]
backends:
  example_backend:
    up_streams:
      - addr: "invalid_address"
"#;
    let result = load_invalid_config("invalid_upstream_address_format_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("invalid socket address"));
}

#[test]
fn duplicate_alt_paths() {
    let yaml = r#"
version: 1

services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      example.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/"
            backend: "example_backend"
            methods_allowed: ["GET"]
          - path: "/b"
            backend: "example_backend"
            methods_allowed: ["GET"]
            alternative_paths: ["/aa"]
          - path: "/aa"
            backend: "example_backend"
            methods_allowed: ["GET"]
backends:
  example_backend:
    up_streams:
      - addr: "127.0.0.1:8001"
"#;
    let result = load_invalid_config("duplicate_alt_paths_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("duplicate endpoint path"));
}

#[test]
fn duplicate_endpoint_paths() {
    let yaml = r#"
version: 1

services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      example.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/"
            backend: "example_backend1"
            methods_allowed: ["GET"]
          - path: "/"
            backend: "example_backend2"
            methods_allowed: ["POST"]
backends:
  example_backend1:
    up_streams:
      - addr: "127.0.0.1:8001"
  example_backend2:
    up_streams:
      - addr: "127.0.0.1:8002"
"#;
    let result = load_invalid_config("duplicate_endpoint_paths_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("duplicate endpoint path"));
}

#[test]
fn duplicate_alt_hostnames() {
    let yaml = r#"
version: 1

services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      example.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        alternative_hostnames: ["example.com"]
        endpoints:
          - path: "/"
            backend: "example_backend1"
            methods_allowed: ["GET"]
backends:
  example_backend1:
    up_streams:
      - addr: "127.0.0.1:8001"
  example_backend2:
    up_streams:
      - addr: "127.0.0.1:8002"
"#;
    let result = load_invalid_config("duplicate_alternative_hostname_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result
        .unwrap_err()
        .contains("duplicate alternative hostname"));
}

#[test]
fn invalid_field() {
    let yaml = r#"
version: 1
invalid_field: 2

services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      example.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/"
            backend: "example_backend1"
            methods_allowed: ["GET"]
backends:
  example_backend1:
    up_streams:
      - addr: "127.0.0.1:8001"
"#;
    let result = load_invalid_config("invalid_field_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("unknown field"));
}

#[test]
fn invalid_method() {
    let yaml = r#"
version: 1

services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      example.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/"
            backend: "example_backend1"
            methods_allowed: ["GET, POST"]
backends:
  example_backend1:
    up_streams:
      - addr: "127.0.0.1:8001"
"#;
    let result = load_invalid_config("invalid_method_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("invalid method"));
}

#[test]
fn invalid_jwt_for_public() {
    let yaml = r#"
version: 1

services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      example.com:
        endpoints:
          - path: "/"
            backend: "example_backend1"
            methods_allowed: ["GET", "POST"]
            jwt_public_key: "../../keys/eddsa_mock_public.pem"
            auth: null
backends:
  example_backend1:
    up_streams:
      - addr: "127.0.0.1:8001"
"#;
    let result = load_invalid_config("invalid_jwt_for_public_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result
        .unwrap_err()
        .contains("public but endpoint jwt key is provided"));
}

#[test]
fn allow_no_host_jwt_public_key() {
    let yaml = r#"
version: 1

services:
  main:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      example.com:
        endpoints:
          - path: "/"
            jwt_public_key: "../../keys/eddsa_mock_public.pem"
            backend: "example_backend1"
            methods_allowed: ["GET"]
backends:
  example_backend1:
    up_streams:
      - addr: "127.0.0.1:8001"
"#;
    let result = load_invalid_config("allow_no_host_jwt_public_key_temp.yaml", yaml);
    assert!(result.is_ok());
}

#[test]
fn forbid_ip_rate_limit_for_unix_domain() {
    let yaml = r#"
version: 1

services:
  main:
    listen:
      addr: "unix:/tmp/some.sock"
    hosts:
      example.com:
        endpoints:
          - path: "/"
            jwt_public_key: "../../keys/eddsa_mock_public.pem"
            backend: "example_backend1"
            ip_rate_limit:
              limit: 100
            methods_allowed: ["GET"]
backends:
  example_backend1:
    up_streams:
      - addr: "127.0.0.1:8001"
"#;
    let result = load_invalid_config("forbid_ip_rate_limit_for_unix_domain_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result
        .unwrap_err()
        .contains("ip rate limiter is not supported for unix domain sockets"));
}

#[test]
fn path_matches_alt_name_not_allowed() {
    let yaml = r#"
version: 1

services:
  main:
    listen:
      addr: "127.0.0.1:8443"
    hosts:
      example.com:
        endpoints:
          - path: "/some_path/*"
            jwt_public_key: "../../keys/eddsa_mock_public.pem"
            backend: "example_backend1"
            methods_allowed: ["GET"]
            alternative_paths: ["/alt_path"]
backends:
  example_backend1:
    up_streams:
      - addr: "127.0.0.1:8001"
"#;
    let result = load_invalid_config("path_matches_alt_name_not_allowed_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result
        .unwrap_err()
        .contains("alternative paths not supported for match`*` endpoint"));
}

#[test]
fn path_wildcard_rewrite_path_not_wildcard() {
    let yaml = r#"
version: 1

services:
  main:
    listen:
      addr: "127.0.0.1:8443"
    hosts:
      example.com:
        endpoints:
          - path: "/some_path/*"
            jwt_public_key: "../../keys/eddsa_mock_public.pem"
            backend: "example_backend1"
            methods_allowed: ["GET"]
            rewrite_path: "/alt_path"
backends:
  example_backend1:
    up_streams:
      - addr: "127.0.0.1:8001"
"#;
    let result = load_invalid_config("path_wildcard_rewrite_path_not_wildcard_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result
        .unwrap_err()
        .contains("rewrite_path must be wildcard for wildcard endpoint"));
}

#[test]
fn path_not_wildcard_rewrite_path_wildcard() {
    let yaml = r#"
version: 1

services:
  main:
    listen:
      addr: "127.0.0.1:8443"
    hosts:
      example.com:
        endpoints:
          - path: "/some_path"
            jwt_public_key: "../../keys/eddsa_mock_public.pem"
            backend: "example_backend1"
            methods_allowed: ["GET"]
            rewrite_path: "/alt_path/*"
backends:
  example_backend1:
    up_streams:
      - addr: "127.0.0.1:8001"
"#;
    let result = load_invalid_config("path_wildcard_rewrite_path_not_wildcard_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result
        .unwrap_err()
        .contains("rewrite_path cannot be wildcard for non-wildcard endpoint"));
}

#[test]
fn multiple_services_load() {
    let yaml = r#"
version: 1

services:
  service1:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      example1.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/"
            backend: "example_backend1"
            methods_allowed: ["GET"]
  service2:
    listen:
      addr: "127.0.0.1:8081"
    hosts:
      example2.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/"
            backend: "example_backend2"
            methods_allowed: ["GET"]
backends:
  example_backend1:
    up_streams:
      - addr: "127.0.0.1:8001"
  example_backend2:
    up_streams:
      - addr: "127.0.0.1:8002"
"#;
    let result = load_invalid_config("multiple_services_load_temp.yaml", yaml);
    assert!(result.is_ok());
}

#[test]
fn duplicate_listen_address() {
    let yaml = r#"
version: 1

services:
  service1:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      example.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/"
            backend: "example_backend"
            methods_allowed: ["GET"]
  service2:
    listen:
      addr: "127.0.0.1:8080"
    hosts:
      example2.com:
        jwt_public_key: "../../keys/eddsa_mock_public.pem"
        endpoints:
          - path: "/"
            backend: "example_backend"
            methods_allowed: ["GET"]
backends:
  example_backend:
    up_streams:
      - addr: "127.0.0.1:8001"
"#;
    let result = load_invalid_config("duplicate_listen_address_temp.yaml", yaml);
    assert!(result.is_err());
    assert!(result
        .unwrap_err()
        .contains("duplicate listen address `127.0.0.1:8080` for service service2"));
}
