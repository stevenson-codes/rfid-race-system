import { Fragment, useState } from "react";
import BibTable, { type Bib } from "./BibTable.tsx";
import RaceClock from "./RaceClock.tsx";
import { usePolling } from "./api.ts";
import "./ResultsPage.css";

type Lap = {
  lap: number;
  elapsed_ms: number;
};

type RunnerResult = Bib & {
  finished: boolean;
  laps: Lap[];
};

type RaceResults = {
  started_at: string | null;
  race_laps: number;
  runners: RunnerResult[];
};

function ResultsPage() {
  const { data: results, error } = usePolling<RaceResults>("/api/race/results");
  const [openBib, setOpenBib] = useState<number | null>(null);

  if (!results) return <p>{error || "Loading results..."}</p>;
  const { started_at, race_laps, runners } = results;

  return (
    <>
      {error && <p role="alert">{error}</p>}
      <RaceClock startedAt={started_at} />
      <h2>Results: {race_laps} laps</h2>
      {runners.length === 0 && <p>Register bibs below to see results</p>}
      {runners.length > 0 && (
        <table className="results">
          <thead>
            <tr>
              <th>Place</th>
              <th>Bib</th>
              <th className="text">Name</th>
              <th>Laps</th>
              <th>Elapsed time</th>
              <th className="text">Status</th>
              <th></th>
            </tr>
          </thead>
          <tbody>
            {runners.map((runner, i) => {
              const last = runner.laps.at(-1);
              const open = openBib === runner.bib;
              return (
                <Fragment key={runner.bib}>
                  <tr>
                    <td>{last ? i + 1 : "–"}</td>
                    <td>{runner.bib}</td>
                    <td className="text">{runner.name}</td>
                    <td>{last?.lap ?? 0}</td>
                    <td>{last ? formatElapsed(last.elapsed_ms) : "–"}</td>
                    <td className="text">{status(runner, started_at)}</td>
                    <td>
                      <button
                        aria-expanded={open}
                        disabled={!last}
                        onClick={() => setOpenBib(open ? null : runner.bib)}
                      >
                        {open ? "Hide laps" : "Show laps"}
                      </button>
                    </td>
                  </tr>
                  {open && last && (
                    <tr>
                      <td colSpan={7}>
                        <LapTable laps={runner.laps} />
                      </td>
                    </tr>
                  )}
                </Fragment>
              );
            })}
          </tbody>
        </table>
      )}
      <BibTable />
    </>
  );
}

function LapTable({ laps }: { laps: Lap[] }) {
  return (
    <table className="results">
      <thead>
        <tr>
          <th>Lap</th>
          <th>Elapsed time</th>
          <th>Lap time</th>
        </tr>
      </thead>
      <tbody>
        {laps.map(({ lap, elapsed_ms }, i) => (
          <tr key={lap}>
            <td>{lap}</td>
            <td>{formatElapsed(elapsed_ms)}</td>
            <td>{formatElapsed(elapsed_ms - (laps[i - 1]?.elapsed_ms ?? 0))}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function status(runner: RunnerResult, startedAt: string | null) {
  if (!startedAt) return "Not started";
  if (runner.finished) return "Finished";
  return runner.laps.length > 0 ? "Running" : "No reads yet";
}

function formatElapsed(ms: number) {
  const tenths = Math.floor(ms / 100);
  const minutes = Math.floor(tenths / 600);
  const seconds = ((tenths % 600) / 10).toFixed(1).padStart(4, "0");
  return `${minutes}:${seconds}`;
}

export default ResultsPage;
