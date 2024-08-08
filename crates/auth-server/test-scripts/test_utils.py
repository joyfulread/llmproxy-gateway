import atexit
from typing import Dict, List
import subprocess
from threading import Thread
import time
import os
import signal


__all__ = [
    "split_dict",
    "run_all_services",
    "ThreadWithErrors",
    "CleanChildProcesses"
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
    PROCESSES[MOCK_SERVER_KEY] = subprocess.Popen(
        ["./crates/auth-server/test-scripts/run-mock-server.sh"],
    )


def run_gateway():
    PROCESSES[GATEWAY_KEY] = subprocess.Popen(
        ["./crates/auth-server/test-scripts/run-gateway.sh"],
    )


def run_auth_server():
    PROCESSES[AUTH_SERVER_KEY] = subprocess.Popen(
        ["./crates/auth-server/test-scripts/run-auth-server.sh"],
    )


def split_dict(input_dict: Dict, n: int) -> List[Dict]:
    """
    Split a dictionary into roughly equal N parts.

    :param input_dict: The dictionary to split.
    :param n: The number of parts to split the dictionary into.
    :return: A tuple of N dictionaries.
    """
    if n <= 0:
        raise ValueError("Number of splits must be a positive integer.")

    # Get the items of the original dictionary
    items = list(input_dict.items())
    total_items = len(items)

    # Determine the size of each chunk
    chunk_size = total_items // n
    remainder = total_items % n

    # Create the result tuple of dictionaries
    result = []
    start = 0

    for i in range(n):
        # Determine the size for this part - add 1 if we still have items in remainder
        end = start + chunk_size + (1 if i < remainder else 0)
        part_dict = dict(items[start:end])
        result.append(part_dict)
        start = end

    return result


class ThreadWithErrors(Thread):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, **kwargs)
        self.error = None

    def run(self):
        try:
            super().run()
        except Exception as e:
            self.error = e


def run_all_services():
    cargo_build_release()
    run_mock_server()
    run_auth_server()
    run_gateway()


class CleanChildProcesses:
    def __enter__(self):
        os.setpgrp() # create new process group, become its leader
    def __exit__(self, type, value, traceback):
        try:
            os.killpg(0, signal.SIGTERM) # kill all processes in my group
        except KeyboardInterrupt:
            # SIGINT is delievered to this process as well as the child processes.
            # Ignore it so that the existing exception, if any, is returned. This
            # leaves us with a clean exit code if there was no exception.
            pass
