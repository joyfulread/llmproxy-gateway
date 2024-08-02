from test_utils import *
import time


def main():
    run_tests("test_proxy_config")
    run_mock_server(ROOT_BACKEND_ADDR0)
    run_mock_server(ROOT_BACKEND_ADDR1)
    run_mock_server(API_BACKEND_ADDR)
    run_gateway(PINGORA_CONFIG, BASIC_CONFIG)
    time.sleep(1)
    run_tests("test_proxy")
    kill_processes([BASIC_CONFIG])
    time.sleep(1)
    run_gateway(PINGORA_CONFIG, TLS_CONFIG)
    time.sleep(1)
    run_tests("test_proxy_tls")


if __name__ == "__main__":
    cargo_build_release()
    main()
