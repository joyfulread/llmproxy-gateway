from test_utils import *
import time


auth_server = "https://auth.example.com"
main_server = "https://www.example.com"
ca = "certs/ca.crt"


# Note: Before running the tests, a redis at localhost:6666 should be running.
def main():
    cargo_build_release()
    run_mock_server()
    run_gateway()
    run_auth_server()
    time.sleep(3600)


if __name__ == "__main__":
    main()
