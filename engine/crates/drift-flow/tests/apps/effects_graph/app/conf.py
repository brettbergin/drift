"""An import that may be the folder's file, or a library's."""
import yaml


def settings(path):
    return yaml.parse(path)
