from test_utils import *
import subprocess
import time


def run_tests(test_name: str):
    code = subprocess.Popen([
        "cargo",
        "test",
        "--release",
        "-p",
        "quic-proxy",
        "--test",
        test_name,
        "--",
        "--nocapture"
    ]).wait()
    if code != 0:
        print("Test", test_name, "failed")
        exit(code)



def main():
    run_all_services()
    time.sleep(1)
    run_tests("test_proxy")


if __name__ == "__main__":
    main()
