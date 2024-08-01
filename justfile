clean:
    cargo clean

develop:
    cd crates/auth-py && unset CONDA_PREFIX && maturin develop --release --verbose

test:
    cd crates/auth-py && python -m unittest discover -v
