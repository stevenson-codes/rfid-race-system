import { useState } from "react";
import { usePolling } from "./api.ts";
import "./PassTable.css";

type Pass = {
  epc: string;
  antenna: number;
  first_seen: string;
  last_seen: string;
  peak_time: string;
  peak_rssi_cdbm: number;
  read_count: number;
};

function PassTable() {
  const [search, setSearch] = useState("");
  const tag = search.trim();
  const { data: passes, error } = usePolling<Pass[]>(
    `/api/passes?${new URLSearchParams({ tag })}`,
  );

  return (
    <section>
      <h2>Latest passes</h2>
      <input
        type="search"
        aria-label="Search by tag"
        placeholder="Search by tag, e.g. 9089"
        value={search}
        onChange={(event) => setSearch(event.target.value)}
      />
      {error && <p role="alert">{error}</p>}
      {passes === null && !error && <p>Loading passes...</p>}
      {passes?.length === 0 && <p>{tag ? "No passes match this tag" : "No passes yet"}</p>}
      {passes && passes.length > 0 && (
        <table className="passes">
          <thead>
            <tr>
              <th>Tag</th>
              <th>Peak time</th>
              <th>Peak signal (dBm)</th>
              <th>Reads</th>
              <th>Duration (s)</th>
              <th>Antenna</th>
            </tr>
          </thead>
          <tbody>
            {passes.map((pass) => (
              <tr key={`${pass.epc} ${pass.first_seen}`}>
                <td className="epc">{pass.epc}</td>
                <td>{formatTime(pass.peak_time)}</td>
                <td>{(pass.peak_rssi_cdbm / 100).toFixed(1)}</td>
                <td>{pass.read_count}</td>
                <td>{secondsBetween(pass.first_seen, pass.last_seen)}</td>
                <td>{pass.antenna}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </section>
  );
}

function formatTime(time: string) {
  return new Date(time).toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "numeric",
    minute: "2-digit",
    second: "2-digit",
    fractionalSecondDigits: 3,
  });
}

function secondsBetween(start: string, end: string) {
  return ((Date.parse(end) - Date.parse(start)) / 1000).toFixed(1);
}

export default PassTable;
