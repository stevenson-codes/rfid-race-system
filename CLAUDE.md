# RFID race system

Race timing with an Impinj R700 RFID reader. The Rust backend reads tag events from the reader's HTTP stream, and a React frontend shows the results.

## Layout

- `backend/`: Rust (axum, tokio, reqwest). Serves on port 3000. All routes live under `/api/`.
  - `src/reader.rs`: talks to the reader. Starts and stops the `default` inventory preset, reads `/api/v1/data/stream` line by line, and reconnects when the stream drops.
  - `src/event.rs`: serde types for the reader's events, and `epc_to_hex` (the reader sends EPCs as URL-safe base64).
  - `src/passes.rs`: `PassFilter` turns raw reads into passes, one row per tag per pass, keeping the strongest read. A pass closes after `PASS_GAP` (2 s) of silence or after `PASS_MAX` (10 s).
  - `src/db.rs`: SQLite through sqlx. Migrations live in `migrations/` and run at startup.
  - `src/bin/streamer.rs`: a fake reader on port 3001 for testing without hardware.
  - `.env` (not committed): `READER_URL` (hostname, no trailing `/`), `READER_USER`, `READER_PASSWORD`. Optional: `DATABASE_URL` (default `sqlite://race.db`), `PORT` (default 3000).
- `frontend/rfid-race-system/`: Vite + React + TypeScript. Proxies `/api` to the backend.
- `docs/progress.md`: what the reader sends, the buffering test results, reader settings changed, and next steps.

## Commands

- Backend: `cargo run`, `cargo test` and `cargo clippy --all-targets`, run from `backend/`.
- Database: `sqlite3 backend/race.db "select * from reads order by id desc limit 10;"`.
- Frontend: `npm run dev` and `npm run lint`, run from `frontend/rfid-race-system/`.

## Code style

- Prefer no comments in code. Explain the code in chat instead: section by section, briefly, in plain language.
- Put all public functions first, then the private helper functions below them.
- Errors: std only (no `anyhow`).
