import os

from app.money import add
from app.net.client import request
from app.settings import setting


def charge(account, amount):
    key = os.environ.get("BILLING_KEY")
    total = add(amount, 1)
    return request(setting("BILLING_URL") + account + key + str(total))


def refund(account):
    return request(setting("BILLING_URL") + "/refund/" + account)
