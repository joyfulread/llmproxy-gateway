clean:
    cargo clean

example:
    python crates/auth-service/tests/test_utils.py

test:
    cargo test --release -p net-parse --lib -- --nocapture
    python3 ./crates/llmproxy-gateway/tests/integration_tests.py

sync:
    rsync -avh --exclude=".*" dockerfiles root@103.84.110.174:/root/

compose:
    ssh root@103.84.110.174 "docker compose -f /root/dockerfiles/compose.yaml build"

compose-up:
    ssh root@103.84.110.174 "docker compose -f /root/dockerfiles/compose.yaml up -d"

compose-ps:
    ssh root@103.84.110.174 "docker compose -f /root/dockerfiles/compose.yaml ps"
