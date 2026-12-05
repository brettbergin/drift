"""Pages, made by joining strings."""
from flask import render_template_string


def page(body):
    return render_template_string("<p>" + str(body) + "</p>")
