#!/bin/bash

RUST_LOG=info ./target/release/auth-server \
    -c crates/auth-server/configs/auth_server_test_conf.yaml
