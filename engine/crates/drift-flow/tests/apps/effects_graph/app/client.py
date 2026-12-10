"""One call from a door."""
from app.doors import fetch, log


def get(url):
    return fetch(url)


def report(url):
    page = get(url)
    log(page)
    return page
