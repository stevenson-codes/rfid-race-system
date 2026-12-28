import { useState } from "react";
import PassTable from "./PassTable.tsx";

const CLOCK_MESSAGES: Record<string, string> = {
  synchronized: "Reader clock is synced",
  unsynchronized: "Reader clock is not synced yet",
  disabled: "Clock sync is turned off on the reader",
};

function App() {
  const [message, setMessage] = useState("");

  async function sendReaderCommand(command: "start" | "stop") {
    try {
      const res = await fetch(`/api/reader/${command}`, { method: "POST" });
      if (!res.ok) throw new Error(await res.text());
      setMessage(command === "start" ? "Reader started" : "Reader stopped");
    } catch (err) {
      setMessage(`Could not ${command} reader: ${err}`);
    }
  }

  async function checkClock() {
    setMessage("Checking reader clock...");
    try {
      const res = await fetch("/api/reader/clock");
      if (!res.ok) throw new Error((await res.text()) || res.statusText);
      const { status } = await res.json();
      setMessage(CLOCK_MESSAGES[status] ?? `Reader clock status: ${status}`);
    } catch (err) {
      setMessage(`Could not check reader clock: ${err}`);
    }
  }

  return (
    <>
      <h1>RFID Race System</h1>
      <button onClick={() => sendReaderCommand("start")}>Start reader</button>
      <button onClick={() => sendReaderCommand("stop")}>Stop reader</button>
      <button onClick={checkClock}>Check clock sync</button>
      <p>{message}</p>
      <PassTable />
    </>
  );
}

export default App;
