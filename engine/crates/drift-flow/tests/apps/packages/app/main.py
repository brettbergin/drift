import os

import absent
import crowd
import fakehttp
import mixed
import single
import speedy
import wrapper
from fakehttp import Session, helpers
from fakehttp.helpers import CaseDict
from tools import text


def sync(url):
    page = fakehttp.get(url)
    session = Session()
    session.get(url)
    return page


def tidy(url):
    headers = CaseDict()
    return helpers.quote(url), headers


def relay(url):
    return wrapper.fetch(url), wrapper.label(url)


def clock():
    return single.stamp(), single.double(2)


def native(values):
    return mixed.fast(values), mixed.slow(values), speedy.go(values)


def workers(worker):
    return crowd.start(worker), crowd.pair(worker)


def elsewhere():
    return absent.call(), text.clean(os.getenv("HOME"))


def quiet():
    return crowd.calm()
