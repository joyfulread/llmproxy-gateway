# Tcp Proxy With QUIC Using mTLS

## Quirks related to QUIC ref-count
- when ref-count goes to 0, the endpoint is closed and cannot be reused.
- connection ref-count is counted in both request (body) and client,
  has to drop all to close the connection.
- has to use wait_for_idle() to notify peer properly on close.
