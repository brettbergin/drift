"""Functions that call themselves, and each other."""
import time


def tick():
    time.sleep(1)


def countdown(left):
    if left:
        tick()
        return countdown(left - 1)
    return 0


def ping(left):
    return pong(left - 1) if left else 0


def pong(left):
    time.time()
    return ping(left)


def even(number):
    return number == 0 or odd(number - 1)


def odd(number):
    return number != 0 and even(number - 1)
