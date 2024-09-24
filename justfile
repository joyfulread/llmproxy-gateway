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

sync-dev:
    rsync -avh --exclude=".*" dockerfiles root@$DEV_SERVER_IP:/root/

compose COMMAND:
    ssh root@$SERVER_IP "docker compose -f /root/dockerfiles/compose.yaml {{COMMAND}}"

compose-up:
    ssh root@$SERVER_IP "docker compose -f /root/dockerfiles/compose.yaml up -d"

test-proxy:
    cargo test -p openai-proxy -- --nocapture

fresh:
    cd db && sea-orm-cli migrate fresh -u mysql://root:password@127.0.0.1:3306/llm4free

up:
    cd db && sea-orm-cli migrate up -u mysql://root:password@127.0.0.1:3306/llm4free

entity:
    sea-orm-cli generate entity -u mysql://root:password@127.0.0.1:3306/llm4free -o db/entity/src --lib

list-model:
    python scripts/list_gpt_models.py
