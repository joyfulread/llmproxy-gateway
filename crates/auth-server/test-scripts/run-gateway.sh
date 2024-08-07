#!/bin/bash

RUST_LOG=info ./target/release/llmproxy-gateway \
    -c crates/auth-server/configs/pingora_conf.yaml \
    -p crates/auth-server/configs/gateway_conf.yaml
