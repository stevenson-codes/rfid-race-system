import { useState, type FormEvent } from "react";
import { sendJson } from "./api.ts";

function RaceClock({ startedAt }: { startedAt: string | null }) {
  const [message, setMessage] = useState("");

  async function startRace() {
    const clicked = new Date();
    if (startedAt && !window.confirm("Start a new race? The results will start again from zero.")) {
      return;
    }
    try {
      await sendJson("POST", "/api/race/start", { started_at: clicked.toISOString() });
      setMessage("Race started");
    } catch (err) {
      setMessage(`Could not start the race at ${formatStart(clicked)}: ${err}`);
    }
  }

  async function correctStart(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const start = new Date(String(new FormData(event.currentTarget).get("start")));
    try {
      await sendJson("PUT", "/api/race/start", { started_at: start.toISOString() });
      setMessage("Start time corrected");
    } catch (err) {
      setMessage(`Could not correct the start time: ${err}`);
    }
  }

  return (
    <section>
      <h2>Race clock</h2>
      <p>{startedAt ? `Started ${formatStart(new Date(startedAt))}` : "No race started yet"}</p>
      <button onClick={startRace}>{startedAt ? "Start new race" : "Start race"}</button>
      {startedAt && (
        <details>
          <summary>Correct the start time</summary>
          <form key={startedAt} onSubmit={correctStart}>
            <input
              type="datetime-local"
              name="start"
              aria-label="Start time"
              step="0.001"
              defaultValue={toLocalInput(new Date(startedAt))}
              required
            />
            <button>Save</button>
          </form>
        </details>
      )}
      <p role="status">{message}</p>
    </section>
  );
}

function formatStart(time: Date) {
  return time.toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "numeric",
    minute: "2-digit",
    second: "2-digit",
    fractionalSecondDigits: 3,
  });
}

function toLocalInput(time: Date) {
  const local = new Date(time.getTime() - time.getTimezoneOffset() * 60_000);
  return local.toISOString().slice(0, -1);
}

export default RaceClock;
