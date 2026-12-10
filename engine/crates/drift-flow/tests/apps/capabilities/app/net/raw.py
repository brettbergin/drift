import socket


def probe(host):
    return socket.create_connection((host, 443))
