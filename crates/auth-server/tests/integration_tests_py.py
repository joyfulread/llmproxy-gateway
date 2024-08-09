from typing import Dict, Tuple, List
from test_utils import *
import time
import csv
from requests import Session
from threading import Thread
import atexit
import urllib3
urllib3.disable_warnings()


N_THREADS = 20
TEST_DATA_CSV = "crates/auth-server/tests/Test Data.csv"
AUTH_SERVER_URL = "https://auth.example.com:8443"
MOCK_SERVER_URL = "https://www.example.com:8443"
TEST_DATA = dict()
with open(TEST_DATA_CSV, 'r') as f:
    reader = csv.reader(f)
    next(reader)
    for line in reader:
        TEST_DATA[line[1]] = line[2]

REFRESH_TOKENS = dict()
ACCESS_TOKENS = dict()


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


THREAD_SESSIONS = [Session() for _ in range(N_THREADS)]
THREAD_DATA = split_dict(TEST_DATA, N_THREADS)


def test_signup(email: str, session: Session):
    pswd = TEST_DATA[email]
    rsp = session.post(
        url=MOCK_SERVER_URL + "/signup",
        json={"email": email, "password": pswd},
        allow_redirects=True,
        verify=False,
    )
    rsp.raise_for_status()
    REFRESH_TOKENS[email] = rsp.cookies.get("refresh_token")
    ACCESS_TOKENS[email] = rsp.text
    print("OK signup", email)


def test_signin(email: str, session: Session):
    pswd = TEST_DATA[email]
    rsp = session.post(
        url=MOCK_SERVER_URL + "/signin",
        json={"email": email, "password": pswd},
        allow_redirects=True,
        verify=False,
    )
    rsp.raise_for_status()
    REFRESH_TOKENS[email] = rsp.cookies.get("refresh_token")
    ACCESS_TOKENS[email] = rsp.text
    print("OK signin", email)


def test_access(email: str, session: Session):
    rsp = session.get(
        url=MOCK_SERVER_URL,
        headers={"Authorization": "Bearer " + ACCESS_TOKENS[email]},
        allow_redirects=True,
        verify=False,
    )
    rsp.raise_for_status()
    print("OK access", rsp.text)


def test_refresh(email: str, session: Session):
    rsp = session.post(
        url=AUTH_SERVER_URL + "/refresh",
        verify=False,
    )
    rsp.raise_for_status()
    ACCESS_TOKENS[email] = rsp.text
    print("OK refresh", rsp.text)


def test_access_should_fail(email: str, session: Session, code):
    rsp = session.get(
        url=MOCK_SERVER_URL,
        headers={"Authorization": "Bearer " + ACCESS_TOKENS[email]},
        allow_redirects=True,
        verify=False,
    )
    assert rsp.status_code == code
    print("OK access denied")


def test_refresh_should_fail(email: str, session: Session, code):
    rsp = session.post(
        url=AUTH_SERVER_URL + "/refresh",
        verify=False,
    )
    assert rsp.status_code == code
    print("OK refresh denied")


def test_normal_flow(test_dat: Dict, ses: Session, thread_id: int):
    time.sleep(thread_id * 0.1)
    ses.trust_env = False
    for email in test_dat.keys():
        # sign up
        test_signup(email, ses)
        # test access
        test_access(email, ses)
        # sign in
        test_signin(email, ses)
        # test access
        test_access(email, ses)
        time.sleep(6)
        # access token timeout
        test_access_should_fail(email, ses, 401)
        # refresh access token
        test_refresh(email, ses)
        # should access
        test_access(email, ses)
        time.sleep(4)
        # refresh token expired
        test_refresh_should_fail(email, ses, 401)
        # sign in again
        test_signin(email, ses)
        test_access(email, ses)
        # should be able to refresh
        time.sleep(1.2)
        test_refresh(email, ses)
        test_access(email, ses)
        # deny frequent access: 503
        test_refresh_should_fail(email, ses, 503)


class ThreadWithErrors(Thread):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, **kwargs)
        self.error = None

    def run(self):
        try:
            super().run()
        except Exception as e:
            self.error = e


def test_func_threads(target_test):
    threads: List[ThreadWithErrors] = []
    for i, (test_dat, ses) in enumerate(zip(THREAD_DATA, THREAD_SESSIONS)):
        thread = ThreadWithErrors(target=target_test, args=[test_dat, ses, i])
        threads.append(thread)
        thread.start()
    err = None
    for thread in threads:
        thread.join()
        if thread.error:
            err = thread.error
    if err is not None:
        raise err


def at_exit():
    for ses in THREAD_SESSIONS:
        ses.close()


atexit.register(at_exit)


# Note: Before running the tests, a redis at localhost:6666 should be running.
def main():
    run_all_services()
    time.sleep(5)
    test_func_threads(test_normal_flow)
    print("All tests passed!")


if __name__ == "__main__":
    main()
