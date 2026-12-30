# RFID race system: progress so far

Last updated: 2026-12-29

## Where things stand

The backend now connects to the real Impinj R700 reader, and the frontend has buttons to start and stop it. Tests on the reader showed that its HTTP stream is reliable enough for race timing once its history buffer is switched on, so the project stays on the HTTP stream instead of moving to MQTT.

The backend turns the raw reads into passes, one row per tag each time it is in range, and stores them in SQLite. That cuts about 172 reads per second down to about 1.4 rows per second. The frontend shows the 100 newest passes and refreshes them every second.

## What the reader sends

The reader at `impinj-17-38-5b.local` answers over HTTPS with a username and password, and its event stream sends one JSON event per line. A 15-second capture with one preset running gave 2,637 events from 18 tags, and every line parsed.

With the `default` preset, a tag read looks like this:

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

The reader has two presets, `default` and `race`. `default` reads from antenna 1. The backend uses `race`, defined in `backend/race_preset.json`, which reads from antennas 1 and 2 with the same radio settings as `default`. The two-antenna version has not been tested on the reader yet. It sends `epcHex` in place of `epc` and leaves out `frequency`, `transmitPowerCdbm` and `tid`:

```json
{"timestamp":"2026-12-24T00:56:03.937523270Z","eventType":"tagInventory",
 "tagInventoryEvent":{"epcHex":"000000000000000000009090","antennaPort":1,"peakRssiCdbm":-7300}}
```

`epcHex` is uppercase. The reader refuses to replace a preset while it is running (409).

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

## Filtering reads into passes

A tag in range is read many times per second, so the backend stores one row per pass instead of every read. A pass opens at a tag's first read. It closes after 2 seconds with no reads from that tag (`PASS_GAP`), or once it has lasted 10 seconds (`PASS_MAX`), so a tag that stays in range still gets a row every 10 seconds. Each row keeps the strongest read and its time.

A 75-second recording with the 9090 tag next to the antenna had 12,913 reads from 13 tags, 172 per second. The 9090 tag gave 38 reads per second at -50 dBm, give or take 1.1 dB, with no gap longer than 101 ms. Tags at the edge of range came and went, with gaps of 1 to 50 seconds.

| Rule tried on the recording | Rows per second | Fewer than raw |
| --- | --- | --- |
| Fixed 1-second window per tag | 7.2 | 24x |
| Fixed 5-second window per tag | 1.9 | 92x |
| Pass: 1 s gap, 10 s cap | 1.8 | 97x |
| **Pass: 2 s gap, 10 s cap (chosen)** | **1.4** | **127x** |
| Pass: 2 s gap, 30 s cap | 1.0 | 174x |

- **Why passes and not fixed windows:** a fixed window cuts a pass that crosses a window boundary into two rows, each with its own peak. A pass window opens and closes with the tag.
- **Why a 2-second gap:** the two strongest tags never went quiet for more than 127 ms, and weaker tags still in range had gaps of up to about 1 s. A shorter gap splits flickering tags at the edge of range into more short passes.
- **Why a 10-second cap:** a tag left near the antenna still shows up every 10 seconds instead of holding one pass open forever.
- **A waved tag stays one pass:** waving the 9090 tag by the antenna moved its signal between -47 and -68 dBm, but it never left range.

**Tested on the reader:**

| Test | Result |
| --- | --- |
| Fresh database, replay of the reader's buffer | 85,210 buffered reads saved as 874 rows in about 6 s |
| 45 s live with the 9090 tag by the antenna | 61 rows. The 9090 tag got one row every 10 s, about 350 reads each, peak -48 dBm |
| Backend killed with `kill -9`, restarted 15 s later | All 9,950 reads from a separate capture fall inside exactly one stored pass. Read counts match for all 94 passes. No duplicates or overlaps |
| Stop button | The reader's `idle` event closed and saved all 9 open passes at once |

**Reader options not used yet:** the reader can suppress repeat reads itself (`tagReporting.reportingIntervalSeconds`), but it keeps only the first read of each interval and loses the strongest one. This is an inventory preset setting. The `race` preset uses session 2 with `dual-target` search, which makes tags answer on every round.

## Reader settings changed

The stream settings were changed, the `race` preset was added and the reader now takes its time from the backend. The reader's certificate and other system settings are as they came.

| Setting | Factory value | Now | What it does |
| --- | --- | --- | --- |
| `eventBufferSize` | 0 (off) | 300,000 (the maximum) | How many events the reader keeps for replay |
| `eventAgeLimitMinutes` | 10 | 1,440 (24 hours, the maximum) | Events older than this are dropped without warning |
| `keepAliveIntervalSeconds` | 30 | 30 | How often an empty line is sent when nothing else is |
| NTP servers | None | The backend computer's address | Where the reader gets its time |

To go back to the factory values, send `PUT /api/v1/http-stream` with `{}` as the body.

## Backend

The backend connects to the reader, turns its reads into passes and stores them in SQLite. It has routes to start and stop the reader and to list the newest passes. It reads settings from `backend/.env`: `READER_URL` (the address, starting with `https://` and with no `/` at the end), `READER_USER` and `READER_PASSWORD`, plus the optional `DATABASE_URL` (default `sqlite://race.db`) and `PORT` (default 3000). Libraries added: `dotenvy` loads `.env`, `sqlx` runs SQLite, `serde` and `serde_json` parse events and `chrono` handles timestamps.

**`reader.rs`** holds a `Reader`: the request tool, the reader's address and the login.

| Function | What it does |
| --- | --- |
| `from_env` | Builds the `Reader` from `.env`. Stops the program with the variable's name if one is missing. |
| `start_inventory` | Puts the `race` preset on the reader, then starts it. A 409 on the first request means `race` is already running, which counts as success. A 409 on the second means something else is running, which is an error. |
| `stop_inventory` | Asks the reader to stop reading. |
| `run_stream` | Loops forever: listen to the stream, and after a drop wait 5 seconds and reconnect. Throws away open passes before each connection, because the replay rebuilds them. |
| `url` | Joins the reader's address and a path. |
| `read_stream` | Splits the stream into lines, parses each event and feeds tag reads to the `PassFilter`. Hands closed passes to the `PassWriter`. Closes all passes after 5 s with no events, and gives up after 90 s with no data, including while waiting for the reader's first reply. |
| `next_line` | Takes one complete line out of the buffer, or nothing if the rest has not arrived yet. |
| `handle_event` | Sends a tag read to the filter. Closes all passes when the reader goes idle. Prints overflow warnings and skips reads without `epcHex`. |

- **The reader is never switched on automatically.** If the reconnect loop did that, a Stop would last only until the next reconnect.
- **Certificate check skipped:** the request tool accepts the reader's self-signed certificate (`danger_accept_invalid_certs`). The connection is still encrypted, but the backend does not confirm it is talking to the real reader. That is fine on a private race network.

**`ntp.rs`** is a small NTP server on UDP port 123. It answers with this computer's time.

- **Why the backend serves the time:** the reader is cabled straight to the computer and cannot reach time servers on the internet.
- **Setup on every connect:** `sync_clock` in `reader.rs` finds the computer address that can reach the reader, makes it the reader's only static NTP server and turns NTP on. Any other static NTP server on the reader is removed. If this fails, the backend prints why and keeps reading.
- **Tested on 2026-12-27:** the reader was 92.5 s behind and matched the computer within about 4 s. The reader then measured its own offset as 0.14 ms.
- **Quick sync at startup:** when the backend starts, it removes its own address from the reader and adds it again, which makes the reader sync within seconds. Later reconnects leave the address alone, so a dropped connection does not reset the sync. Restarting the backend during a race does.
- **What it does not do:** it does not set the computer's own clock, which macOS looks after. The Mac was 3.5 s behind internet time that day until macOS corrected it, so check it before a race (see `manual-tests.md`).

**`event.rs`** has the serde types for the reader's events: `tagInventory`, `inventoryStatus` and `overflow`, with any other type parsed as `Other`.

**`passes.rs`** holds the `PassFilter`, with one open pass per tag. Reads from different antennas count towards the same pass.

| Function | What it does |
| --- | --- |
| `add_read` | Takes one read. Closes every pass that has been quiet for more than 2 s or has lasted 10 s. Skips reads already stored. Returns the passes it closed. |
| `close_all` | Closes every open pass. |
| `discard_open` | Throws away open passes without saving them. |

**`writer.rs`** holds the `PassWriter`. It queues closed passes and saves them in order. If a write fails, it keeps them and tries again after 1 second.

**`db.rs`** opens `race.db` (creating it if needed), runs the migrations in `migrations/`, and writes passes in one transaction per batch.

| Column in `passes` | Meaning |
| --- | --- |
| `epc` | Tag ID in hex |
| `antenna` | Antenna that got the strongest read |
| `first_seen`, `last_seen` | First and last read of the pass |
| `peak_time`, `peak_rssi_cdbm` | Time and strength of the strongest read, in hundredths of a dBm |
| `read_count` | Number of reads in the pass |

- **No duplicates after a reconnect:** every reconnect replays the whole buffer. At startup the backend loads each tag's last stored `last_seen` and skips reads at or before it. A unique key on `epc` and `first_seen` catches anything else.
- **Passes open during a crash are not lost:** they were never saved, so their reads come after the tag's last stored pass and the replay rebuilds them.
- **Tests:** `cargo test` runs 29 unit tests for lap counting, bibs and races, event parsing, NTP replies, line splitting, finding each tag's last stored pass, listing the newest passes, the pass rules (including a replay after a reconnect) and retrying a failed write.

**`main.rs`** loads `.env`, opens the database, shares one `Reader` between the routes and the stream job (using `Arc`), gives the routes the database through `AppState`, and starts the web server.

| Route | What it does | Reply |
| --- | --- | --- |
| `POST /api/reader/start` | Starts the reader | 204, or 502 with the reason |
| `POST /api/reader/stop` | Stops the reader | 204, or 502 with the reason |
| `GET /api/reader/clock` | Asks the reader whether its clock is synced | 200 with `{"status": ...}` (`synchronized`, `unsynchronized` or `disabled`), or 502 with the reason |
| `GET /api/passes` | Lists the 100 newest passes, newest first. `?tag=` keeps only tags containing that text | 200 with JSON, or 500 with the reason |
| `GET /api/bibs` | Lists the registered bibs | 200 with JSON |
| `POST /api/bibs` | Registers `{"bib", "epc", "name"}` | 201, 400 if invalid, or 409 if the bib or tag is taken |
| `DELETE /api/bibs/{bib}` | Removes a bib | 204, or 404 |
| `POST /api/race/start` | Starts a new race at `{"started_at"}` | 201 |
| `PUT /api/race/start` | Corrects the latest race's start time | 204, or 404 if no race has started |
| `GET /api/race/results` | Standings and laps for the latest race | 200 with JSON |

All backend routes live under `/api/`, so other addresses are left for frontend pages.

## Race results

`race.rs` works out the results from the stored passes on every request, so correcting the start time or registering a bib late updates them. Bibs are in the `bibs` table and start times in `races`; the latest race is the one shown.

The race is 12.5 laps of a 400 m track. Runners start half a lap before the antennas, so crossing 1 is lap 0.5 and crossing 13 is the finish.

- **One crossing can be several passes**, so passes starting within 10 s of the first count as one crossing, timed at the strongest read.
- **A new crossing** needs 40 s since the last one began, and 10 s without a read of that tag. The first needs 20 s since the start.
- **A missed read is not repaired:** the runner shows one lap too few, with one lap time about twice as long as the others.

## Frontend

The page has a **Start reader** and a **Stop reader** button in place of the old hello and goodbye buttons. Each sends a POST to `/api/reader/start` or `/api/reader/stop` and shows "Reader started", "Reader stopped" or the error. A **Check clock sync** button asks `/api/reader/clock` and shows whether the reader's clock is synced. The frontend is a Vite and React app in `frontend/rfid-race-system/`, and Vite forwards `/api` requests to the backend on port 3000.

Below the buttons, `PassTable.tsx` fetches `/api/passes` every second and shows the passes in a table. Times are in the browser's time zone. A pass appears once it has closed, so a tag held by the antenna shows up after about 10 seconds. If a fetch fails, the page shows the error, keeps the last rows and tries again.

## Repository

- **`.gitignore`** covers `.env`, which holds the reader's password, and the SQLite files (`*.db`, `*.db-shm`, `*.db-wal`).
- **`CLAUDE.md`** at the repository root describes the layout and commands, plus the code style: prefer no comments in code (explain it in conversation instead), put all public functions first and the private helpers below them, and use only the standard library for errors (no `anyhow`).

## Open questions and next steps

- [x] Split the stream into lines and read each event into a Rust type with serde, skipping keep-alive lines.
- [x] Drop repeat reads: skip any event whose timestamp is at or before the last one saved.
- [x] Save reads to a database. SQLite through sqlx, which can move to Postgres later.
- [x] Add routes the frontend can poll for stored passes, and show them on the page.
- [x] Decide how a race time is taken from a pass: results use the peak time. The first and last reads are stored too.
- [ ] Test the results page with the real reader, walking or running tags past the antenna.
- [ ] Decide how to correct a lap when a read is missed.
- [ ] Test a real pass, walking a tag past the antenna, to check the 2 s gap. So far only a still tag and a waved tag have been tested.
- [ ] Decide whether stopping the backend with Ctrl+C should also stop the reader. Leaving it running keeps reads buffered if the backend crashes mid-race.
- [x] Set up clock sync (NTP) on the reader. Connect the backend before a race so the first sync does not happen during one: if the clock goes back, reads are skipped until it catches up.
- [ ] Check whether the history buffer survives a reader reboot. It has not been tested and is probably lost.
- [ ] Later, if the system runs on a shared network: check the reader's certificate properly, either by trusting only this reader's certificate or by installing a named certificate on the reader.
