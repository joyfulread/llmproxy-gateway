clean:
    cargo clean

test:
    cargo test --release -p net-parse --lib -- --nocapture
    python3 ./crates/llmproxy-gateway/tests/integration_tests.py

compose:
    docker compose -f ./dockerfiles/compose.yaml build --build-arg BINARY_DIR=target/release
