from typing import Dict, List
import subprocess
import atexit


__all__ = [
    "run_mock_server",
    "run_gateway",
    "run_auth_server",
    "cargo_build_release",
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


def run_mock_server():
    PROCESSES[MOCK_SERVER_KEY] = subprocess.Popen(["./crates/auth-server/test-scripts/run-mock-server.sh"])


def run_gateway():
    PROCESSES[GATEWAY_KEY] = subprocess.Popen(["./crates/auth-server/test-scripts/run-gateway.sh"])


def run_auth_server():
    PROCESSES[AUTH_SERVER_KEY] = subprocess.Popen(["./crates/auth-server/test-scripts/run-auth-server.sh"])


def kill_processes(keys: List[str]):
    for key in keys:
        p = PROCESSES.get(key)
        if p:
            p.terminate()
            del PROCESSES[key]


def kill_all():
    for _, p in PROCESSES.items():
        p.terminate()


atexit.register(kill_all)
