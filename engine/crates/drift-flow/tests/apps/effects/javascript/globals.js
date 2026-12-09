// The globals: what a script has without importing anything. Read by
// drift's tests and never run.

async function me() {
  const answer = await fetch("/api/me"); // => net.http::fetch
  return answer.json();
}

function legacy(url) {
  const xhr = new XMLHttpRequest(); // => net.http::XMLHttpRequest
  xhr.open("GET", url); // not: open is a method of the request made above
  xhr.send();
  navigator.sendBeacon("/seen", url); // => net.http::navigator.sendBeacon
}

function live(url) {
  return new WebSocket(url); // => net.raw::WebSocket
}

function stamp() {
  const now = Date.now(); // => clock::Date.now
  const today = new Date(); // => clock::Date
  const epoch = new Date(0); // not: a Date made from a number reads no clock
  const parsed = Date.parse("2020-01-01"); // not: Date.parse reads no clock
  const took = performance.now(); // => clock::performance.now
  return [now, today, epoch, parsed, took, today instanceof Date];
}

function pick(list) {
  const at = Math.floor(Math.random() * list.length); // => random::Math.random
  const id = crypto.randomUUID(); // => random.secure::crypto.randomUUID
  return [list[at], id];
}

function config() {
  const port = process.env.PORT || "3000"; // => env::process.env
  const { HOME } = process.env; // => env::process.env
  const key = process.env["API_KEY"]; // => env::process.env
  return { port, HOME, key };
}

function report(message) {
  console.log(message); // => stream::console.log
  process.stderr.write(message + "\n"); // => stream::process.stderr.write
  console.error(Date.now()); // => stream::console.error ; clock::Date.now
}

function remember(name) {
  localStorage.setItem("name", name); // not: a browser's own storage is no effect yet
  setTimeout(report, 1000, name); // not: a timer set is not the clock read
}
