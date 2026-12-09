"""A second way to encrypt, with another library."""
from Crypto.Cipher import AES


def encrypt_field(key, value):
    cipher = AES.new(key, AES.MODE_GCM)
    return cipher.encrypt(value)
