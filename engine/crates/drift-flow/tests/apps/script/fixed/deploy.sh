#!/bin/bash
# The deploy script with the calls that carried what it was handed to
# eval and a shell taken out. It is read by drift's tests and never run.

build() {
    local target="$1"
    make -- "$target"
}

notify() {
    read -r message
    printf '%s\n' "$message" | mail ops
}

build "$@"
notify
