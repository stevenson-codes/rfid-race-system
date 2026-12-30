# RFID race system

Race timing with an Impinj R700 RFID reader. The Rust backend reads tag events from the reader's HTTP stream, and a React frontend shows the results.

## Layout

- `backend/`: Rust (axum, tokio, reqwest). Serves on port 3000. All routes live under `/api/`.
  - `src/reader.rs`: talks to the reader. Puts `race_preset.json` on the reader as the `race` preset, starts and stops it, reads `/api/v1/data/stream` line by line, and reconnects when the stream drops.
  - `src/ntp.rs`: small NTP server on UDP port 123 that gives out this computer's time. On every connect, `reader.rs` sets it as the reader's only static NTP server.
  - `src/event.rs`: serde types for the reader's events. EPCs come from `epcHex` (uppercase hex), which the `race` preset turns on.
  - `src/passes.rs`: `PassFilter` turns raw reads into passes, one row per tag per pass, keeping the strongest read. A pass closes after `PASS_GAP` (2 s) of silence or after `PASS_MAX` (10 s).
  - `src/race.rs`: turns stored passes into laps and standings. Lap rules (12.5 laps, minimum lap time) are constants at the top.
  - `src/writer.rs`: `PassWriter` queues closed passes and retries until they are saved.
  - `src/db.rs`: SQLite through sqlx. Migrations live in `migrations/` and run at startup.
  - `.env` (not committed): `READER_URL` (address starting with `https://`, no trailing `/`), `READER_USER`, `READER_PASSWORD`. Optional: `DATABASE_URL` (default `sqlite://race.db`), `PORT` (default 3000).
- `frontend/rfid-race-system/`: Vite + React + TypeScript. Proxies `/api` to the backend. `/` shows passes and `/results` shows the race clock, results and registered bibs.
- `docs/manual-tests.md`: checks to run with the real reader before merging changes to the reader code.
- `docs/progress.md`: what the reader sends, the buffering test results, reader settings changed, and next steps.

## Commands

- Backend: `cargo run`, `cargo test` and `cargo clippy --all-targets`, run from `backend/`.
- Database: `sqlite3 backend/race.db "select * from passes order by id desc limit 10;"`.
- Frontend: `npm run dev` and `npm run lint`, run from `frontend/rfid-race-system/`.

## Code style

- Prefer no comments in code. Explain the code in chat instead: section by section, briefly, in plain language.
- Put all public functions first, then the private helper functions below them.
- Errors: std only (no `anyhow`).
