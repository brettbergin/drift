"""Three calls from a door."""
from app.api import profile
from app.doors import fetch


def show(user):
    return profile(user)


def both(user):
    page = show(user)
    return page or fetch(user)
