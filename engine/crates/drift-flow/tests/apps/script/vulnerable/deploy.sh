#!/bin/bash
# A deploy script written to be wrong. It is read by drift's tests and
# never run.

build() {
    local target="$1"
    run_step "make $target"
}

notify() {
    read -r message
    bash -c "echo $message | mail ops"
}

build "$@"
notify
