clean:
    cargo clean

test:
    cargo test --release -p llmproxy-gateway --lib -- --nocapture
    python3 ./crates/llmproxy-gateway/tests/integration_tests.py
