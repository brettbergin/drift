// Names that are a function's own because it is handed them or puts
// a value in them. Read by drift's tests and never run.
const https = require("https");

function withClient(fetch, url) {
  return fetch(url); // not: fetch is what the function is handed
}

function withClock(Date) {
  return Date.now(); // not: Date is what the function is handed
}

function withModule(https, url) {
  return https.get(url); // not: https is what the function is handed, not the module
}

function direct(url) {
  return https.get(url); // => net.http:https:get
}

function local(url) {
  const console = { log: () => {} };
  console.log(url); // not: console is a value this function made
}
