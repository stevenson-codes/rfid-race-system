import { useState } from "react";

function App() {
  // What we show on screen; starts empty until the button is clicked
  const [message, setMessage] = useState("");

  async function getHello() {
    try {
      const res = await fetch("/api/hello", { method: "GET" });
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      setMessage(await res.text());
    } catch (err) {
      setMessage(`Could not reach backend: ${err}`);
    }
  }

  async function postBye() {
    try {
      const res = await fetch("/api/goodbye", { method: "POST" });
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      setMessage("Sent goodbye!");
    } catch (err) {
      setMessage(`Could not reach backend: ${err}`);
    }
  }

  return (
    <>
      <h1>RFID Race System</h1>
      <button onClick={getHello}>Call /hello</button>
      <button onClick={postBye}>Call /bye</button>
      <p>{message}</p>
    </>
  );
}

export default App;
