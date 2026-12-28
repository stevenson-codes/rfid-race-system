#!/bin/bash

cd "$(dirname "$0")" || exit 1

backend_pid=
frontend_pid=

stop_all() {
    trap - EXIT
    trap '' INT TERM HUP
    for pid in $backend_pid $frontend_pid; do
        kill -TERM -- "-$pid" 2>/dev/null
    done
    wait 2>/dev/null
}

trap stop_all EXIT
trap 'exit 130' INT
trap 'exit 143' TERM HUP

set -m
(cd backend && exec cargo run) </dev/null &
backend_pid=$!
(cd frontend/rfid-race-system && exec npm run dev) </dev/null &
frontend_pid=$!
set +m

while true; do
    if ! kill -0 "$backend_pid" 2>/dev/null; then
        echo "Backend stopped, shutting down"
        exit 1
    fi
    if ! kill -0 "$frontend_pid" 2>/dev/null; then
        echo "Frontend stopped, shutting down"
        exit 1
    fi
    sleep 1
done
