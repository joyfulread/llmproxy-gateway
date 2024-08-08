import atexit
from typing import Dict, List
import subprocess
from threading import Thread
import time
import os
import signal


__all__ = [
    "run_all_services",
    "kill_all"
]


PROCESSES: Dict[str, subprocess.Popen] = {}
MOCK_SERVER_KEY = "mock-server"
GATEWAY_KEY = "gateway"
AUTH_SERVER_KEY = "auth-server"


def cargo_build_release():
    subprocess.Popen([
        "cargo",
        "build",
        "--release",
        "--all-targets"
    ]).wait()


def run_mock_server(log_level: str = "info"):
    PROCESSES[MOCK_SERVER_KEY] = subprocess.Popen(
        [
            "target/release/mock-server",
            "unix:/tmp/mock-server-1.sock"
        ],
        env={"RUST_LOG": log_level},
    )


def run_gateway(log_level: str = "info"):
    PROCESSES[GATEWAY_KEY] = subprocess.Popen(
        [
            "target/release/llmproxy-gateway",
            "-c",
            "crates/auth-server/configs/pingora_conf.yaml",
            "-p",
            "crates/auth-server/configs/gateway_conf.yaml",
        ],
        env={"RUST_LOG": log_level},
    )


def run_auth_server(log_level: str = "info"):
    PROCESSES[AUTH_SERVER_KEY] = subprocess.Popen(
        [
            "target/release/auth-server",
            "-c",
            "crates/auth-server/configs/auth_server_test_conf.yaml"
        ],
        env={"RUST_LOG": log_level},
    )


def run_all_services():
    cargo_build_release()
    run_mock_server()
    run_auth_server()
    run_gateway()


def kill_all():
    for process in PROCESSES.values():
        process.terminate()
    for process in PROCESSES.values():
        process.wait()
    PROCESSES.clear()


atexit.register(kill_all)
