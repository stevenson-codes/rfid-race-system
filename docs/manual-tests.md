# Manual tests with the real reader

`cargo test` checks the logic but never talks to a reader. Run the checks below before merging a change to `reader.rs`, `race_preset.json` or the start and stop routes, and once before a race.

The quick check takes about 5 minutes. Run the recovery checks as well when a change touches connecting, reconnecting or saving.

## Setup

1. Check that `backend/.env` has `READER_URL`, `READER_USER` and `READER_PASSWORD`.
2. From `backend/`, run `cargo run`. The terminal should print `NTP server listening on port 123`, `Connected to reader stream` and `Reader is set to sync its clock from ...`. The reader then resends its stored reads, so older passes may be saved first.
3. From `frontend/rfid-race-system/`, run `npm run dev` and open the address it prints.
4. Have one tag ready, and keep it away from the antenna until a step asks for it.

## Quick check

| # | Do this | Expect |
| --- | --- | --- |
| 1 | Press **Start reader** | The page says "Reader started". The backend prints `Started inventory preset 'race'`. |
| 2 | Press **Start reader** again | The page still says "Reader started". The backend prints `Inventory preset 'race' was already running`. |
| 3 | Wave the tag past the antenna, then take it out of range | A `Saved ...` line with the tag's ID within about 6 seconds. |
| 4 | Hold the tag by the antenna for 25 seconds | A `Saved ...` line for the tag about every 10 seconds. |
| 5 | With the tag still there, press **Stop reader** | The page says "Reader stopped". The backend prints `reader is idle` and saves the open pass at once. |
| 6 | Leave the backend running for 2 minutes | No `Stream disconnected` line. |

## Recovery checks

**Backend restart.** No reads should be lost or saved twice.

1. Start the reader and hold the tag by the antenna.
2. Stop the backend with Ctrl+C, wait 15 seconds, and run `cargo run` again. Keep the tag in place throughout.
3. Expect `Saved ...` lines that cover the 15 seconds the backend was off.
4. Run the overlap query below.

**Lost connection.** The backend should notice and recover without a restart.

1. With the reader running, disconnect the backend computer from the network for 2 minutes. Leave the reader plugged in, because its stored reads may not survive losing power.
2. Expect `Stream disconnected` within about 90 seconds, then a new attempt after each `Reconnecting in 5 seconds...`.
3. Reconnect the network. Expect `Connected to reader stream`, then the passes from the gap.
4. Run the overlap query below.

## Checking the clocks

Run these before a race, with the backend running. The first shows how far this computer is from internet time, in seconds:

```sh
sntp time.apple.com
```

The second asks the reader about its sync, from `backend/`. Expect `synchronized` within about 10 seconds of connecting:

```sh
(source .env; curl -sk -u "$READER_USER:$READER_PASSWORD" "$READER_URL/api/v1/system/time/ntp")
```

## Checking the database

Run these from `backend/`. Times are in UTC and come from the reader's clock.

The latest passes:

```sh
sqlite3 race.db "select * from passes order by id desc limit 10;"
```

Passes of the same tag that overlap in time. The answer should be `0`:

```sh
sqlite3 race.db "select count(*) from passes a join passes b on a.epc = b.epc and a.id < b.id and a.first_seen <= b.last_seen and b.first_seen <= a.last_seen;"
```

## If a check fails

| What you see | Likely cause |
| --- | --- |
| `Could not connect to reader` | Wrong `READER_URL` or login, or the reader is off or on another network |
| "Could not start reader" with a 409 | Another preset is running. Press **Stop reader**, then **Start reader**. |
| `Connected to reader stream`, but no `Saved ...` lines | The reader may be running a preset other than `race`, and reads without `epcHex` are skipped without a message. Press **Stop reader**, then **Start reader**. |
| Changes to `race_preset.json` have no effect | `race` was already running. Press **Stop reader**, then **Start reader**. |
| `Could not start NTP server` | Another program is using UDP port 123, such as a second copy of the backend. The reader's clock will drift until this is fixed. |
| The reader stays `unsynchronized` | A firewall on this computer may be blocking UDP port 123 |
| `Could not save ... passes, will retry` | The database file is locked, for example by an unfinished edit in another program |
