"""A fourth way: at the top of a script."""
from Crypto.Cipher import AES

KEY = b"0123456789abcdef"

cipher = AES.new(KEY, AES.MODE_ECB)
print(cipher.encrypt(b"sixteen byte msg"))
