# RFID race system: progress so far

Last updated: 2026-12-23

## Where things stand

The backend now connects to the real Impinj R700 reader, and the frontend has buttons to start and stop it. Tests on the reader showed that its HTTP stream is reliable enough for race timing once its history buffer is switched on, so the project stays on the HTTP stream instead of moving to MQTT.

The backend prints each event it receives but does not yet split the stream into lines, parse events or save them anywhere.

## What the reader sends

The reader at `impinj-17-38-5b.local` answers over HTTPS with a username and password, and its event stream sends one JSON event per line. A 15-second capture with one preset running gave 2,637 events from 18 tags, and every line parsed.

A tag read looks like this:

```json
{"timestamp":"2026-12-23T21:45:26.335147730Z","eventType":"tagInventory",
 "tagInventoryEvent":{"epc":"AAAAAAAAAAAAAJCH","antennaPort":1,
   "peakRssiCdbm":-6550,"frequency":918750,"transmitPowerCdbm":3300}}
```

- **Tag ID (`epc`):** URL-safe base64, sometimes without the `=` padding. `AAAAAAAAAAAAAJCH` is hex `000000000000000000009087`. The test tag waved during the tests is `AAAAAAAAAAAAAJCQ` (hex `…9090`).
- **Repeats:** a tag sitting near the antenna is read hundreds of times. One tag gave 426 reads in 15 seconds, so the backend has to drop repeats before saving results.
- **Other event types:** `inventoryStatus` (the reader switched to `running` or `idle`) and `overflow` (the buffer was full and old reads were dropped).
- **Line endings:** every line ends in `\r\n`. When nothing else is sent for 30 seconds, the reader sends an empty `\r\n` line to show it is still there.

| Action | Request | Reply |
| --- | --- | --- |
| Check status | `GET /api/v1/status` | 200 with `running` or `idle` |
| Start reading | `POST /api/v1/profiles/inventory/presets/default/start` | 204, or 409 if already running |
| Stop reading | `POST /api/v1/profiles/stop` | 204, even if already stopped |
| Event stream | `GET /api/v1/data/stream` | 200, stays open |
| Stream settings | `GET` / `PUT /api/v1/http-stream` | 200 / 204 |
| API description | `GET /api/v1/openapi.json` | 200 (`/openapi.json` only redirects to the web page) |

`default` is the only preset on the reader, and it reads from antenna 1.

## Buffering: HTTP stream instead of MQTT

The HTTP stream keeps every read across a backend restart once the reader's history buffer is on, so MQTT is not needed. The plan was to switch to MQTT if reads made while the backend was down were lost.

The test: connect for 5 seconds, disconnect for 10 seconds while the reader keeps reading, then reconnect.

| Buffer setting | Reads from the 10 s gap | What arrived on reconnect |
| --- | --- | --- |
| Off (factory setting, size 0) | Lost | Live reads only |
| On (100,000 events) | All delivered | Every buffered event from the start, then live reads, with no gap over 1 s |

Further tests with the buffer on:

- **Every reconnect replays the whole buffer**, including events already received. The stream has no "resume from here" option.
- **Timestamps are unique and in order** (5,343 of 5,343 distinct), so the backend can skip anything at or before the last timestamp it saved.
- **The buffer outlives the inventory.** It still replays after the reader is stopped or its settings change.
- **Two clients at once** with the same login each got their own full replay, and neither was disconnected.
- **When the buffer fills,** the oldest tag reads are dropped and the replay starts with an `overflow` event that gives the count and time range dropped. In a test with a 1,000-event buffer it reported 10,265 dropped.
- **Replay is fast:** about 30,000 events per second, so a full 300,000-event buffer takes about 10 seconds.

## Reader settings changed

Only the stream settings were changed. The reader's certificate, clock and other system settings are as they came.

| Setting | Factory value | Now | What it does |
| --- | --- | --- | --- |
| `eventBufferSize` | 0 (off) | 300,000 (the maximum) | How many events the reader keeps for replay |
| `eventAgeLimitMinutes` | 10 | 1,440 (24 hours, the maximum) | Events older than this are dropped without warning |
| `keepAliveIntervalSeconds` | 30 | 30 | How often an empty line is sent when nothing else is |

To go back to the factory values, send `PUT /api/v1/http-stream` with `{}` as the body.

## Backend

The backend replaces the hello-world routes with a connection to the real reader and two routes to control it. It runs on port 3000 and reads the reader's address and login from `backend/.env`: `READER_URL` (the hostname, with no `/` at the end), `READER_USER` and `READER_PASSWORD`. The only new library is `dotenvy`, which loads that file.

**`reader.rs`** holds a `Reader`: the request tool, the reader's address and the login.

| Function | What it does |
| --- | --- |
| `from_env` | Builds the `Reader` from `.env`. Stops the program with the variable's name if one is missing. |
| `start_inventory` | Asks the reader to start reading. A 409 means it was already running, which counts as success. |
| `stop_inventory` | Asks the reader to stop reading. |
| `run_stream` | Loops forever: listen to the stream, and after a drop wait 5 seconds and reconnect. |
| `url` | Joins the reader's address and a path. |
| `read_stream` | Connects to the stream and prints what arrives. Gives up after 90 seconds of silence. |

- **The reader is never switched on automatically.** If the reconnect loop did that, a Stop would last only until the next reconnect.
- **Certificate check skipped:** the request tool accepts the reader's self-signed certificate (`danger_accept_invalid_certs`). The connection is still encrypted, but the backend does not confirm it is talking to the real reader. That is fine on a private race network.

**`main.rs`** loads `.env`, shares one `Reader` between the routes and the stream job (using `Arc`), and starts the web server.

| Route | What it does | Reply |
| --- | --- | --- |
| `POST /api/reader/start` | Starts the reader | 204, or 502 with the reason |
| `POST /api/reader/stop` | Stops the reader | 204, or 502 with the reason |

All backend routes live under `/api/`, so other addresses are left for frontend pages. `src/bin/streamer.rs`, the fake reader on port 3001, is unchanged and no longer used by the backend.

## Frontend

The page has a **Start reader** and a **Stop reader** button in place of the old hello and goodbye buttons. Each sends a POST to `/api/reader/start` or `/api/reader/stop` and shows "Reader started", "Reader stopped" or the error. The frontend is a Vite and React app in `frontend/rfid-race-system/`, and Vite forwards `/api` requests to the backend on port 3000.

## Repository

- **`.gitignore`** covers `.env`, which holds the reader's password.
- **`CLAUDE.md`** at the repository root describes the layout and commands, plus the code style: prefer no comments in code (explain it in conversation instead), put private helper functions below the public functions that use them, and use only the standard library for errors (no `anyhow`).

## Open questions and next steps

- [ ] Split the stream into lines and read each event into a Rust type with serde, skipping keep-alive lines.
- [ ] Drop repeat reads: skip any event whose timestamp is at or before the last one saved.
- [ ] Save reads to Postgres (using sqlx), then add routes the frontend can poll for results.
- [ ] Decide whether stopping the backend with Ctrl+C should also stop the reader. Leaving it running keeps reads buffered if the backend crashes mid-race.
- [ ] Set up clock sync (NTP) on the reader. Its clock was about 88 seconds behind the Mac, and race times come from the reader's timestamps.
- [ ] Check whether the history buffer survives a reader reboot. It has not been tested and is probably lost.
- [ ] Later, if the system runs on a shared network: check the reader's certificate properly, either by trusting only this reader's certificate or by installing a named certificate on the reader.
