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
QUIC_PROXY_KEY = "quic-proxy-server"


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


def run_all_services():
    cargo_build_release()
    run_quic_proxy()


def kill_all():
    for process in PROCESSES.values():
        process.terminate()
    for process in PROCESSES.values():
        process.wait()
    PROCESSES.clear()


atexit.register(kill_all)
