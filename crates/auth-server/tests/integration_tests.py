from test_utils import run_all_services, kill_all
import subprocess
import time

def run_tests(test_name: str):
    code = subprocess.Popen([
        "cargo",
        "test",
        "--release",
        "-p",
        "auth-server",
        "--test",
        test_name,
        "--",
        "--nocapture"
    ]).wait()
    if code != 0:
        print("Test", test_name, "failed")
        exit(code)


# Note: Before running the tests, a redis at localhost:6666 should be running.
def main():
    run_all_services()
    time.sleep(5)
    run_tests("integration_tests_h1")
    kill_all()
    time.sleep(3)
    run_all_services()
    time.sleep(5)
    run_tests("integration_tests_h2")
    print("All tests passed!")


if __name__ == "__main__":
    main()
