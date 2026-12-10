"""Run by cron: nothing calls it."""
import urllib.request

page = urllib.request.urlopen("https://example.test/ping")
print(page.status)
