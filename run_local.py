#!/usr/bin/python3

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
DB_SERVICE_KEY = "db-service"
API_SERVICE_KEY = "api-service"
GATEWAY_KEY = "gateway"
AUTH_SERVER_KEY = "auth-server"
EMAIL_SERVICE_KEY = "email-service"
AUTH_SERVICE_KEY = "auth-service"
STATIC_SERVER_KEY = "static-server"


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
            "unix:/tmp/mock-server.sock"
        ],
        env={"RUST_LOG": log_level},
    )


def run_db_service(log_level: str = "info"):
    PROCESSES[DB_SERVICE_KEY] = subprocess.Popen(
        [
            "target/release/db-service",
            "-c",
            "run_local/db-service.yaml"
        ],
        env={"RUST_LOG": log_level},
    )


def run_api_service(log_level: str = "info"):
    PROCESSES[API_SERVICE_KEY] = subprocess.Popen(
        [
            "target/release/api-service",
            "-c",
            "run_local/api-service.yaml"
        ],
        env={"RUST_LOG": log_level},
    )


def run_gateway(log_level: str = "info"):
    PROCESSES[GATEWAY_KEY] = subprocess.Popen(
        [
            "target/release/llmproxy-gateway",
            "-c",
            "run_local/pingora_conf.yaml",
            "-p",
            "run_local/gateway_conf.yaml",
        ],
        env={"RUST_LOG": log_level},
    )


def run_auth_server(log_level: str = "info"):
    PROCESSES[AUTH_SERVER_KEY] = subprocess.Popen(
        [
            "target/release/auth-server",
            "-c",
            "run_local/auth-server.yaml"
        ],
        env={"RUST_LOG": log_level},
    )


def run_auth_service(log_level: str = "info"):
    PROCESSES[AUTH_SERVICE_KEY] = subprocess.Popen(
        [
            "target/release/auth-service",
            "-c",
            "run_local/auth-service.yaml"
        ],
        env={"RUST_LOG": log_level},
    )


def run_email_service(log_level: str = "info"):
    PROCESSES[EMAIL_SERVICE_KEY] = subprocess.Popen(
        [
            "target/release/email-service",
            "-c",
            "run_local/email-service.yaml"
        ],
        env={"RUST_LOG": log_level},
    )

def run_static_server(log_level: str = "info"):
    PROCESSES[STATIC_SERVER_KEY] = subprocess.Popen(
        [
            "target/release/static-web-server",
            "-c",
            "run_local/static-server.yaml"
        ],
        env={"RUST_LOG": log_level},
    )


def run_all_services():
    cargo_build_release()
    run_mock_server()
    run_db_service()
    run_api_service()
    run_auth_server()
    run_auth_service()
    run_email_service()
    run_static_server()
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
