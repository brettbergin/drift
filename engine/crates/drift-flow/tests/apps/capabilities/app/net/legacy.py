"""The older way out, still used by the reports."""
import http.client


def fetch(host, path):
    connection = http.client.HTTPSConnection(host)
    connection.request("GET", path)
    return connection.getresponse()
