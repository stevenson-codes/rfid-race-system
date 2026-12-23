# RFID race system

Race timing with an Impinj R700 RFID reader. The Rust backend reads tag events from the reader's HTTP stream, and a React frontend shows the results.

## Layout

- `backend/`: Rust (axum, tokio, reqwest). Serves on port 3000. All routes live under `/api/`.
  - `src/reader.rs`: talks to the reader. It starts the `default` inventory preset and reads `/api/v1/data/stream`, reconnecting when the stream drops.
  - `src/bin/streamer.rs`: a fake reader on port 3001 for testing without hardware.
  - `.env` (not committed): `READER_URL` (hostname, no trailing `/`), `READER_USER`, `READER_PASSWORD`.
- `frontend/rfid-race-system/`: Vite + React + TypeScript. Proxies `/api` to the backend.
- `docs/progress.md`: what the reader sends, the buffering test results, reader settings changed, and next steps.

## Commands

- Backend: `cargo run` and `cargo clippy --all-targets`, run from `backend/`.
- Frontend: `npm run dev` and `npm run lint`, run from `frontend/rfid-race-system/`.

## Code style

- Prefer no comments in code. Explain the code in chat instead: section by section, briefly, in plain language.
- Put all public functions first, then the private helper functions below them.
- Errors: std only (no `anyhow`).
