from test_utils import run_all_services, CleanChildProcesses
import time
import os


if __name__ == "__main__":
    with CleanChildProcesses():
        run_all_services()
        time.sleep(3600)
