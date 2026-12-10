"""Calls nothing here says the target of."""
from app.client import get


def nightly(worker):
    return worker.fetch("/nightly")


def mixed(worker, url):
    worker.fetch(url)
    return get(url)
