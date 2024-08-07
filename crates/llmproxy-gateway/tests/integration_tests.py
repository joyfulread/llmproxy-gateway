from test_utils import *
import time


def launch_mock_servers():
    run_mock_server(ROOT_BACKEND_ADDR0)
    run_mock_server(ROOT_BACKEND_ADDR1)
    run_mock_server(API_BACKEND_ADDR)


def kill_mock_servers():
    kill_processes([ROOT_BACKEND_ADDR0, ROOT_BACKEND_ADDR1, API_BACKEND_ADDR])


def test_no_tls_h2():
    launch_mock_servers()
    run_gateway(PINGORA_CONFIG, BASIC_CONFIG, log_level="info")
    time.sleep(1)
    run_tests("test_proxy_h2")
    kill_processes([BASIC_CONFIG])
    kill_mock_servers()


def test_no_tls_h1():
    launch_mock_servers()
    run_gateway(PINGORA_CONFIG, BASIC_H1_CONFIG, log_level="info")
    time.sleep(1)
    run_tests("test_proxy_h1")
    kill_processes([BASIC_H1_CONFIG])
    kill_mock_servers()


def test_tls_h2():
    launch_mock_servers()
    run_gateway(PINGORA_CONFIG, TLS_CONFIG, log_level="info")
    time.sleep(1)
    run_tests("test_proxy_tls_h2")
    kill_processes([TLS_CONFIG])
    kill_mock_servers()


def test_tls_h1():
    launch_mock_servers()
    run_gateway(PINGORA_CONFIG, TLS_CONFIG, log_level="info")
    time.sleep(1)
    run_tests("test_proxy_tls_h1")
    kill_processes([TLS_CONFIG])
    kill_mock_servers()


def main():
    gen_certs("example.com", "certs")
    gen_key("mock", "keys")
    gen_key("mock-auth", "keys")
    gen_key("mock-refresh", "keys")
    cargo_build_release()
    run_tests("test_proxy_config")
    test_no_tls_h2()
    time.sleep(1)
    test_no_tls_h1()
    time.sleep(1)
    test_tls_h2()
    time.sleep(1)
    test_tls_h1()


if __name__ == "__main__":
    main()
