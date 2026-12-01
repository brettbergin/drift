"""Reports, as files on disk."""
import os

from flask import send_file

REPORTS = "/var/reports"


def export_report(name):
    path = os.path.join(REPORTS, name)
    return send_file(path)
