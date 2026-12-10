"""Two calls from a door, through a module."""
from app import client


def profile(user):
    return client.get("/users/" + user)
