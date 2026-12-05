"""A line in the system log for what was done."""
import os


def save(line):
    os.system("logger " + line)
