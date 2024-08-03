from test_utils import *
import time


def launch_mock_servers():
    run_mock_server(ROOT_BACKEND_ADDR0)
    run_mock_server(ROOT_BACKEND_ADDR1)
    run_mock_server(API_BACKEND_ADDR)


def main():
    run_tests("test_proxy_config")
    launch_mock_servers()
    run_gateway(PINGORA_CONFIG, BASIC_CONFIG)
    time.sleep(1)
    run_tests("test_proxy")
    kill_processes([BASIC_CONFIG])
    time.sleep(1)
    run_gateway(PINGORA_CONFIG, TLS_CONFIG)
    time.sleep(1)
    run_tests("test_proxy_tls")


if __name__ == "__main__":
    gen_certs("example.com", "certs")
    gen_key("mock", "keys")
    cargo_build_release()
    main()
