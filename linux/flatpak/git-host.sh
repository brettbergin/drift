#!/bin/sh
# git inside drift's Flatpak: the host's git, with your own settings and
# credentials, run in the folder drift asked for.
exec flatpak-spawn --host --watch-bus --directory="$PWD" git "$@"
