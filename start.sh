#!/bin/bash

cd "$(dirname "$0")" || exit 1

backend_pid=
frontend_pid=
trap 'kill "$backend_pid" "$frontend_pid" 2>/dev/null || true' EXIT

(cd backend && cargo run) &
backend_pid=$!
(cd frontend/rfid-race-system && npm run dev) &
frontend_pid=$!

wait -n "$backend_pid" "$frontend_pid"
