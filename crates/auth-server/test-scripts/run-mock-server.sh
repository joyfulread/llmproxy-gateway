#!/bin/bash

RUST_LOG=info ./target/release/mock-server unix:/tmp/mock-server-1.sock
