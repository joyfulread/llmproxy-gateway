# Service Gateway

## Deployment

### Systemd

Restart command:
```sh
systemctl reload llmproxy-gateway.service
```

llmproxy-gateway.service:
```
[Service]
Type=forking
PIDFile=/run/llmproxy-gateway.pid
ExecStart=/bin/llmproxy-gateway -d -c /etc/llmproxy-gateway.conf -p /etc/llmproxy-gateway-proxy.conf
ExecReload=kill -QUIT $MAINPID
ExecReload=/bin/llmproxy-gateway -u -d -c /etc/llmproxy-gateway.conf -p /etc/llmproxy-gateway-proxy.conf
```

### Check if configuration is valid

```sh
llmproxy-gateway -t -c /etc/llmproxy-gateway.conf -p /etc/llmproxy-gateway-proxy.conf
```

### Zero downtime restart

```sh
kill -QUIT $MAINPID
llmproxy-gateway -u -d -c /etc/llmproxy-gateway.conf -p /etc/llmproxy-gateway-proxy.conf
```

## Configuration

### Pingora command line arguments

```sh
Command-line options

Usage: llmproxy-gateway [OPTIONS] --proxy-conf <PROXY_CONF>

Options:
  -u, --upgrade                  This is the base set of command line arguments for a pingora-based service
  -d, --daemon                   Whether this server should run in the background
  -t, --test                     This flag is useful for upgrading service where the user wants to make sure the new service can start before shutting down the old server process.
  -c, --conf <CONF>              The path to the configuration file.
  -p, --proxy-conf <PROXY_CONF>  The path to the proxy configuration file.
  -h, --help                     Print help
```

### Pingora server configuration

- server_config.yaml
```yaml
# Example YAML configuration for pingora server

# Version of the configuration
# This should be incremented whenever the configuration schema changes
version: 1

# Enable or disable daemon mode
# When true, the server runs in the background
daemon: false

# Path to the error log file
# If not specified, the errors will be logged to StdErr
error_log: "/var/log/pingora_error.log"

# Path to the PID file for the server
# This file will be created when running in the background
pid_file: "/var/run/pingora.pid"

# Path to the upgrade socket for zero downtime restarts
upgrade_sock: "/tmp/pingora_upgrade.sock"

# User to run the server as after daemonization
# Leave as null to run under the current user
user: "nobody"

# Group to run the server as after daemonization
# Leave as null to run under the current group
group: "nogroup"

# Number of threads each service should use
# This impacts the number of concurrent requests the server can handle
threads: 4

# Allow work stealing between threads of the same service
# Setting this to false may improve performance in some workloads
work_stealing: true

# Path to the CA file for SSL/TLS connections
# If empty, the default trust store location will be used
ca_file: "/etc/ssl/certs/ca-certificates.crt"

# Grace period in seconds before starting the final step of graceful shutdown
# This allows existing connections to finish before shutdown
grace_period_seconds: 10

# Timeout in seconds for the final step of graceful shutdown
# After this time, the server will forcefully shut down
graceful_shutdown_timeout_seconds: 5

# Unstable options for client connectors

# IPv4 addresses for a client connector to bind to
client_bind_to_ipv4:
  - "192.168.1.1" # Add the desired IPv4 address here
  - "192.168.1.2" # Additional binds can be added

# IPv6 addresses for a client connector to bind to
client_bind_to_ipv6: # Leave empty if not needed
  - "2001:db8::1" # Add the desired IPv6 address here

# Keepalive pool size for client connections to upstream services
upstream_keepalive_pool_size: 128

# Number of dedicated thread pools for upstream connection establishment
# Leave empty if not needed
upstream_connect_offload_threadpools: 4

# Number of threads per dedicated upstream connection establishment pool
# Leave empty if not needed
upstream_connect_offload_thread_per_pool: 2

# Enable writing of TLS keys to a file specified by the SSLKEYLOG environment variable
# Useful for debugging traffic with tools like Wireshark
upstream_debug_ssl_keylog: true
```

### Proxy configuration

Note that we do not expect over 100 hosts or over 100 endpoints per host
as our algorithm uses linear search (which is significantly faster than
hashmap, tree, or binary search for small datasets).

```yaml
# Proxy Configuration File Example

# Configuration file format.
version: 1

# hosts:
#
# A collection of host configurations, each specified by a pure domain name without scheme, port, path, or query.
# Each host maps to a set of endpoint configurations.
#
# Note that we do not expect over 100 hosts or over 100 endpoints per host
# as our algorithm uses linear search (which is significantly faster than
# hashmap, tree, or binary search for small datasets).
hosts:
  # Example host configuration for "example.com"
  api.llm4free.com:
    # JWT public key path for verifying JWT tokens.
    # Required fields: true if any endpoint requires authentication
    jwt_public_key: "../keys/eddsa_mock_public.pem"

    # Define the endpoints for "example.com"
    endpoints:
      # Endpoint configuration for the root path
      "/":
        # Backend identifier as in the backends section
        backend: "example_root_backend"
        # HTTP methods allowed for this endpoint. An empty list allows all methods.
        # Required fields: true
        methods_allowed: ["GET", "POST"]
        # Rate limit for the endpoint in requests per second by IP address.
        # Note: This is used only when the endpoint requires authentication.
        # Required fields: false
        # Default: 5
        ip_rate_limit_per_sec: 10
        # Rate limit for the endpoint in requests per second by user ID.
        # Note: This is used only when the endpoint requires authentication.
        # Required fields: false
        # Default: 5
        user_id_rate_limit_per_sec: 15
        # Flag indicating whether the endpoint is public and does not require authentication.
        # Required fields: false
        # Default: false
        is_public: true

      # Endpoint configuration for a specific path "/api"
      "/api":
        # Backend identifier as in the backends section
        backend: "example_api_backend"
        # Allow all HTTP methods
        methods_allowed: []
        # Example rate limits
        ip_rate_limit_per_sec: 20
        user_id_rate_limit_per_sec: 30
        # This endpoint requires authentication
        is_public: false

# backends:
#
# Define the upstream addresses for the backends. Each backend should have at least one upstream address.
backends:
  example_root_backend:
    # List of upstream addresses for load balancing. At least one upstream is required.
    # Note: No load balancing is done if the list contains only one upstream.
    # Required fields: true
    up_streams:
      - addr: "127.0.0.1:8001"
        weight: 1
      - addr: "unix:/tmp/server.socket"
        weight: 2
    # Health check endpoint for the upstreams. If not specified, default TCP health check is used.
    # Required fields: false
    # Default: None
    health_check: "/_health"

  example_api_backend:
    # Example upstream address for the API backend
    up_streams:
      - addr: "tcp://127.0.0.1:8002"
    # Default health check endpoint
    health_check: "/_api_health"

# listen:
#
# Address configuration for listening to incoming connections.
#
# Note: Use either NoTls or Tls configuration.
# Required fields: true

# For TCP or Unix socket without TLS
listen:
  addr: "127.0.0.1:8080" # Example: "unix:/path/to/socket" for Unix socket

# To use TLS, uncomment the following lines
# listen:
#   addr: "127.0.0.1:8443"  # TCP address for TLS
#   cert_path: "/mock/path/to/cert.pem"   # TLS certificate chain path
#   key_path: "/mock/path/to/key.pem"     # TLS private key path

# prometheus:
#
# Address for Prometheus metrics scraping. If not specified, Prometheus is disabled.
# Required fields: false
# Default values: None
# prometheus: "127.0.0.1:9090"

# sentry:
#
# Sentry DSN for error reporting.
#
# Note: Sentry URI should be `https://`.
# Required fields: false
# Default values: None
# sentry: "https://example@sentry.io/123456"
```
