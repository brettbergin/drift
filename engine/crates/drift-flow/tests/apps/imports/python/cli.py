"""The same pages from a terminal."""
import sys

from web import page


def main():
    print(page(sys.argv[1]))
