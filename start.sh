#!/bin/bash

cd "$(dirname "$0")" || exit 1

trap 'kill 0' EXIT

(cd backend && cargo run) &
(cd frontend/rfid-race-system && npm run dev) &

wait
