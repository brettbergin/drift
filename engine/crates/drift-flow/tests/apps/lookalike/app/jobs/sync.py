import time

import httpx


def fetch_again(address, tries=3, pause=0.5):
    # Copied from the net helper, around httpx.
    failure = None
    for n in range(tries):
        try:
            reply = httpx.get(address, timeout=10)
            reply.raise_for_status()
            return reply
        except httpx.HTTPError as problem:
            failure = problem
            time.sleep(pause * (n + 1))
    raise failure


def total_prices(items):
    total = 0
    for item in items:
        if item.active:
            total += item.price * item.quantity
        else:
            total -= item.refund
    return total
