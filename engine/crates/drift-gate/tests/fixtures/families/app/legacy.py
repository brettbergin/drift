"""Written before the assertions: each a second way, accepted as debt."""
import hashlib
import os
import random
import secrets
import sqlite3
import subprocess
import urllib.request

import bcrypt
from Crypto.Cipher import AES


def seal_old(key, data):
    return AES.new(key, AES.MODE_GCM).encrypt(data)


def twice(key):
    first = AES.new(key, AES.MODE_GCM)
    second = AES.new(key, AES.MODE_GCM)
    return first, second


def remember(password, salt):
    return hashlib.pbkdf2_hmac("sha256", password, salt, 1000)


def remember_again(password, salt):
    return bcrypt.hashpw(password, salt)


def checksum(data):
    return hashlib.sha256(data).hexdigest()


def nonce():
    return secrets.token_hex(16), os.urandom(8)


def dice():
    return random.randint(1, 6)


def store(path):
    return sqlite3.connect(path)


def fetch(url):
    return urllib.request.urlopen(url).read()


def run(command):
    return subprocess.run(command)
