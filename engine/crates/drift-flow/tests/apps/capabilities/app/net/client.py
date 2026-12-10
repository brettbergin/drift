"""How most of the app calls out."""
import urllib.request


def request(url):
    return urllib.request.urlopen(url)
