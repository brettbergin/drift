// TSX: a component that reaches the browser's doors. Read by drift's
// tests and never run.
import { useEffect, useState } from "react";

type Me = { name: string; seen: Date };

export function Profile({ id }: { id: string }) {
  const [me, setMe] = useState<Me | null>(null);

  useEffect(() => {
    fetch(`/api/users/${id}`) // => net.http::fetch
      .then((answer) => answer.json())
      .then(setMe)
      .catch((wrong) => console.error(wrong)); // => stream::console.error
  }, [id]);

  const theme = localStorage.getItem("theme"); // not: a browser's own storage is no effect yet
  const year = new Date().getFullYear(); // => clock::Date
  const key = Math.random().toString(36); // => random::Math.random
  const seen = () => navigator.sendBeacon("/seen", id); // => net.http::navigator.sendBeacon

  return (
    <a key={key} className={theme ?? "light"} onClick={seen}>
      {me ? me.name : "..."} ({year})
    </a>
  );
}
