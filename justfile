clean:
    cargo clean

develop:
    cd crates/auth-py && unset CONDA_PREFIX && maturin develop --release --verbose

test:
    cargo test --release -p llmproxy-gateway --lib -- --nocapture
    python3 ./crates/llmproxy-gateway/tests/integration_tests.py
    just develop
    python3 -m unittest crates.auth-py.tests.TestAuthPyModule -v
