import subprocess
import atexit
from typing import Dict, List, Optional
import os

GATEWAY_BIN = "target/release/llmproxy-gateway"
MOCK_SERVER_BIN = "target/release/mock-server"
TEST_CONFIG = "crates/llmproxy-gateway/tests/test_configs/"

PROCESSES: Dict[str, subprocess.Popen] = {}

__all__ = [
    "PINGORA_CONFIG",
    "BASIC_CONFIG",
    "BASIC_H1_CONFIG",
    "TLS_CONFIG",
    "ROOT_BACKEND_ADDR0",
    "ROOT_BACKEND_ADDR1",
    "API_BACKEND_ADDR",
    "run_mock_server",
    "run_gateway",
    "run_tests",
    "kill_processes",
    "cargo_build_release",
    "gen_key",
    "gen_certs",
]

PINGORA_CONFIG = TEST_CONFIG + "pingora_config.yaml"
BASIC_CONFIG = TEST_CONFIG + "basic_config.yaml"
BASIC_H1_CONFIG = TEST_CONFIG + "basic_config_h1.yaml"
TLS_CONFIG = TEST_CONFIG + "tls_config.yaml"

ROOT_BACKEND_ADDR0 = "unix:/tmp/mock-server-1.sock"
ROOT_BACKEND_ADDR1 = "unix:/tmp/mock-server-3.sock"
API_BACKEND_ADDR = "unix:/tmp/mock-server-2.sock"

def gen_certs(domain: str, dir: str):
    # skip if dir exists
    if os.path.exists(dir):
        return
    subprocess.Popen([
        "./scripts/gen_certs.sh",
        domain,
        dir
    ]).wait()


def gen_key(name: str, dir: str):
    subprocess.Popen([
        "./scripts/gen_key.sh",
        name,
        dir
    ]).wait()


def cargo_build_release():
    subprocess.Popen([
        "cargo",
        "build",
        "--release",
        "--all-targets"
    ]).wait()



def run_mock_server(listen: str):
    """listen address as key"""
    PROCESSES[listen] = subprocess.Popen([
        MOCK_SERVER_BIN,
        listen
    ])


def run_gateway(
    pingora_config_path: str,
    proxy_config_path: str,
    log_level: Optional[str] = None
):
    """proxy_config_path as key"""
    env = None if log_level == None else {"RUST_LOG": log_level}
    PROCESSES[proxy_config_path] = subprocess.Popen([
        GATEWAY_BIN,
        "-c",
        pingora_config_path,
        "-p",
        proxy_config_path
    ], env = env)


def run_tests(test_name: str):
    code = subprocess.Popen([
        "cargo",
        "test",
        "--release",
        "-p",
        "llmproxy-gateway",
        "--test",
        test_name
    ]).wait()
    if code != 0:
        print("Test", test_name, "failed")
        exit(code)


def kill_processes(keys: List[str]):
    for key in keys:
        p = PROCESSES.get(key)
        if p:
            p.terminate()
            del PROCESSES[key]


def kill_all():
    for p in PROCESSES.values():
        p.terminate()
    for p in PROCESSES.values():
        p.wait()


atexit.register(kill_all)
