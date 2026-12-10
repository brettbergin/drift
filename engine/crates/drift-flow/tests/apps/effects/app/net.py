import http.client
import urllib.request as request
import socket as sock
from smtplib import SMTP
from subprocess import Popen as Spawn, run
import urllib.request
import requests


def fetch(host):
    conn = http.client.HTTPSConnection(host)
    conn.request("GET", "/")
    page = request.urlopen("https://" + host)
    again = urllib.request.urlopen("https://" + host)
    return page, again, conn.getresponse()


def raw(host):
    link = sock.socket()
    link.connect((host, 80))
    return sock.create_connection((host, 80))


def mail(host, text):
    server = SMTP(host)
    server.sendmail("a@example.com", "b@example.com", text)


def start(command):
    Spawn(command)
    return run(command)


def library(url):
    return requests.get(url)
