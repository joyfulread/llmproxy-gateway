set dotenv-load

default:
  just --list

clean:
    cargo clean

example:
    python crates/auth-service/tests/test_utils.py

test:
    cargo test --release -p net-parse --lib -- --nocapture
    python3 ./crates/llmproxy-gateway/tests/integration_tests.py

sync:
    rsync -avh --exclude=".*" dockerfiles root@$SERVER_IP:/root/

compose COMMAND:
    ssh root@$SERVER_IP "docker compose -f /root/dockerfiles/compose.yaml {{COMMAND}}"

compose-up:
    ssh root@$SERVER_IP "docker compose -f /root/dockerfiles/compose.yaml up -d"

test-proxy:
    cargo test -p openai-proxy -- --nocapture
