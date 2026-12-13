import { useState } from "react";

function App() {
  // What we show on screen; starts empty until the button is clicked
  const [message, setMessage] = useState("");

  async function callBackend() {
    try {
      const res = await fetch("/api/hello");
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      setMessage(await res.text());
    } catch (err) {
      setMessage(`Could not reach backend: ${err}`);
    }
  }

  return (
    <>
      <h1>RFID Race System</h1>
      <button onClick={callBackend}>Call /hello</button>
      <p>{message}</p>
    </>
  );
}

export default App;
