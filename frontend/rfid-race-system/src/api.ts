import { useEffect, useState } from "react";

const POLL_INTERVAL_MS = 1000;

export async function sendJson(method: string, url: string, body?: unknown) {
  const res = await fetch(url, {
    method,
    headers: body === undefined ? undefined : { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (!res.ok) throw new Error((await res.text()) || res.statusText);
}

export function usePolling<T>(url: string) {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState("");

  useEffect(() => {
    let stopped = false;
    let timer: number | undefined;

    async function poll() {
      try {
        const res = await fetch(url);
        if (!res.ok) throw new Error((await res.text()) || res.statusText);
        const latest: T = await res.json();
        if (stopped) return;
        setData(latest);
        setError("");
      } catch (err) {
        if (stopped) return;
        setError(`Could not load data, retrying: ${err}`);
      }
      timer = window.setTimeout(poll, POLL_INTERVAL_MS);
    }

    poll();
    return () => {
      stopped = true;
      window.clearTimeout(timer);
    };
  }, [url]);

  return { data, error };
}
