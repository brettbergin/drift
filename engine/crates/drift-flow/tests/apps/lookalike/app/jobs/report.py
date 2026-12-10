import time

from app.net.retry import get_with_retry


def fetch_report(url, attempts=3, delay=0.5):
    for attempt in range(attempts):
        response = get_with_retry(url, attempts=1, delay=delay)
        if response.ok:
            return response
        time.sleep(delay * (attempt + 1))
    return None
