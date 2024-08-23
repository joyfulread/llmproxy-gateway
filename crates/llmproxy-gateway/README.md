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

ExecStartPre=/bin/llmproxy-gateway -t -c /etc/llmproxy-gateway.conf -p /etc/llmproxy-gateway-proxy.conf
ExecStart=/bin/llmproxy-gateway -d -c /etc/llmproxy-gateway.conf -p /etc/llmproxy-gateway-proxy.conf

ExecReload=/bin/llmproxy-gateway -t -c /etc/llmproxy-gateway.conf -p /etc/llmproxy-gateway-proxy.conf
ExecReload=kill -QUIT $MAINPID
ExecReload=/bin/llmproxy-gateway -u -d -c /etc/llmproxy-gateway.conf -p /etc/llmproxy-gateway-proxy.conf

ExecStop=kill -TERM $MAINPID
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

### Pingora server configuration and Proxy configuration

see ./configs folder.
