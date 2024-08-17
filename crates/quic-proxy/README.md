# Tcp Proxy With QUIC Using mTLS

## Quirks related to QUIC ref-count
- connection ref-count is counted in both request (body) and client,
  has to drop all to close the connection.
- has to use wait_for_idle() to notify peer properly on close.

## TODO
- TODO: adjust max-h2-stream settings for openai-proxy
- TODO: stream compression
