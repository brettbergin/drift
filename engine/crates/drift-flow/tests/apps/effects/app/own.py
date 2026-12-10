import time
from .storage import open
from helpers import urlopen, getenv
from . import socket
from app import subprocess


def print(text):
    return text


def show(text, input):
    print(text)
    return input("> ")


def read(path):
    handle = open(path)
    page = urlopen(path)
    link = socket.socket()
    subprocess.run(path)
    return handle, page, link, getenv("HOME")


def wait(time):
    return time.sleep(1)


def now():
    return time.time()
