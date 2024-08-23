# llm4free

## Introduction

- llmproxy-gateway: service gateway
- auth-server: authentication service

## Gateway functions
- [x] routing
    - [x] basic wildcard support (startswith match)
- [x] authentication
- [x] rate limit
- [x] body size limit
- [x] health check
- [x] load balance
- [ ] health change observation

## Todo
- [ ] payment
- [ ] admin management (system email notification)
- [ ] service monitoring (e.g. prometheus)
