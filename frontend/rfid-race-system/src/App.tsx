import { useState } from "react";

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

  return (
    <>
      <h1>RFID Race System</h1>
      <button onClick={() => sendReaderCommand("start")}>Start reader</button>
      <button onClick={() => sendReaderCommand("stop")}>Stop reader</button>
      <p>{message}</p>
    </>
  );
}

export default App;
