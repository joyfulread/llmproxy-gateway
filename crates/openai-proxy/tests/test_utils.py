import atexit
from typing import Dict, List
import subprocess
from threading import Thread
import time


__all__ = [
    "run_all_services",
    "kill_all"
]


PROCESSES: Dict[str, subprocess.Popen] = {}
QUIC_PROXY_KEY = "quic-proxy-server"
OPENAI_PROXY_KEY = "openai-proxy"
GATEWAY_KEY = "llmproxy-gateway"
MOCK_SERVER_KEY = "mock-server"


def cargo_build_release():
    subprocess.Popen([
        "cargo",
        "build",
        "--release",
        "--all-targets"
    ]).wait()


def run_quic_proxy(log_level: str = "info"):
    PROCESSES[QUIC_PROXY_KEY] = subprocess.Popen(
        [
            "target/release/quic-proxy-server",
            "-c",
            "crates/quic-proxy/configs/test_server_config.yaml",
        ],
        env={"RUST_LOG": log_level},
    )


def run_gateway(log_level: str = "info"):
    PROCESSES[GATEWAY_KEY] = subprocess.Popen(
        [
            "target/release/llmproxy-gateway",
            "-p",
            "crates/openai-proxy/config/gateway.yaml",
            "-c",
            "crates/openai-proxy/config/pingora_config.yaml"
        ],
        env={"RUST_LOG": log_level},
    )


def run_openai_proxy(log_level: str = "info"):
    PROCESSES[OPENAI_PROXY_KEY] = subprocess.Popen(
        [
            "target/release/openai-proxy",
            "-c",
            "crates/openai-proxy/config/test_config_secret.yaml",
        ],
        env={"RUST_LOG": log_level},
    )


def run_mock_server(log_level: str = "info"):
    PROCESSES[MOCK_SERVER_KEY] = subprocess.Popen(
        [
            "target/release/mock-server",
            "127.0.0.1:8080",
        ],
        env={"RUST_LOG": log_level},
    )


def run_all_services():
    cargo_build_release()
    run_quic_proxy()
    run_mock_server()
    run_openai_proxy()
    run_gateway()


def kill_all():
    for process in PROCESSES.values():
        process.terminate()
    for process in PROCESSES.values():
        process.wait()
    PROCESSES.clear()


atexit.register(kill_all)


if __name__ == "__main__":
    run_all_services()
    time.sleep(3600)
