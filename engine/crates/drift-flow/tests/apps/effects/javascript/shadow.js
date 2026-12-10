// Names a file makes itself, called as a door is. None of these is
// the door. Read by drift's tests and never run.
const cache = new Map();

function fetch(key) {
  return cache.get(key); // not: get is a method of the file's own Map
}

function exec(step) {
  return step();
}

const readFileSync = (name) => cache.get(name);

function warm(keys) {
  for (const key of keys) {
    fetch(key); // not: fetch is this file's own function
  }
  exec(() => keys.length); // not: exec is this file's own function, and child_process is not imported
  return readFileSync("index"); // not: readFileSync is this file's own, and fs is not imported
}

class Client {
  request(path) {
    return this.get(path); // not: a method of the file's own class
  }

  get(path) {
    return cache.get(path);
  }
}

function call(client, path) {
  client.request(path); // not: request is a method of something handed in, not of the module http
  return new Client().get(path); // not: a method of the file's own class
}

function later() {
  return Math.random() > 0.5 ? warm([]) : call(null, "/"); // => random::Math.random
}
