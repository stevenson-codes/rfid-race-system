import { useState, type FormEvent } from "react";
import { sendJson, usePolling } from "./api.ts";

const TAG_LENGTH = 24;

export type Bib = {
  bib: number;
  epc: string;
  name: string;
};

function BibTable() {
  const { data: bibs, error } = usePolling<Bib[]>("/api/bibs");
  const [message, setMessage] = useState("");

  async function addBib(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = event.currentTarget;
    const fields = new FormData(form);
    const bib = String(fields.get("bib"));
    const epc = String(fields.get("epc")).trim() || bib.padStart(TAG_LENGTH, "0");
    try {
      await sendJson("POST", "/api/bibs", { bib: Number(bib), epc, name: fields.get("name") });
      setMessage(`Bib ${bib} registered`);
      form.reset();
      form.querySelector("input")?.focus();
    } catch (err) {
      setMessage(`Could not register bib ${bib}: ${err}`);
    }
  }

  async function removeBib(bib: number) {
    try {
      await sendJson("DELETE", `/api/bibs/${bib}`);
      setMessage(`Bib ${bib} removed`);
    } catch (err) {
      setMessage(`Could not remove bib ${bib}: ${err}`);
    }
  }

  return (
    <section>
      <h2>Registered bibs</h2>
      <form className="bib-form" onSubmit={addBib}>
        <label>
          Bib
          <input name="bib" type="number" min="1" required />
        </label>
        <label>
          Name
          <input name="name" />
        </label>
        <label>
          Tag
          <input name="epc" className="epc" placeholder="Blank: bib number padded with zeros" />
        </label>
        <button>Register</button>
      </form>
      <p role="status">{message}</p>
      {error && <p role="alert">{error}</p>}
      {bibs?.length === 0 && <p>No bibs registered yet</p>}
      {bibs && bibs.length > 0 && (
        <table className="results">
          <thead>
            <tr>
              <th>Bib</th>
              <th className="text">Name</th>
              <th className="text">Tag</th>
              <th></th>
            </tr>
          </thead>
          <tbody>
            {bibs.map(({ bib, epc, name }) => (
              <tr key={bib}>
                <td>{bib}</td>
                <td className="text">{name}</td>
                <td className="text epc">{epc}</td>
                <td>
                  <button aria-label={`Remove bib ${bib}`} onClick={() => removeBib(bib)}>
                    Remove
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </section>
  );
}

export default BibTable;
