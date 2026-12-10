import time

from app.net.client import request
from app.net.legacy import fetch
from app.settings import setting


def stamp():
    return time.time()


def nightly():
    page = fetch(setting("REPORT_HOST"), "/nightly")
    return request("https://example.test/seen"), page, stamp()
