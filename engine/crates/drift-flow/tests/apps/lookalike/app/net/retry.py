import time

import requests


def get_with_retry(url, attempts=3, delay=0.5):
    """Fetch a URL, trying again when it fails."""
    last = None
    for attempt in range(attempts):
        try:
            response = requests.get(url, timeout=10)
            response.raise_for_status()
            return response
        except requests.RequestException as error:
            last = error
            time.sleep(delay * (attempt + 1))
    raise last
