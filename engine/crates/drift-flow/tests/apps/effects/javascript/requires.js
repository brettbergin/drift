// CommonJS: each way `require` hands a built-in over. Read by drift's
// tests and never run.
const http = require("http");
const https = require("node:https");
const fs = require("fs");
const { readFileSync, writeFileSync: save } = require("node:fs");
const { spawn: run } = require("child_process");
const crypto = require("crypto");
const { env } = require("node:process");
const axios = require("axios");
const { get } = require("./http");

function page(url, done) {
  http.get(url, done); // => net.http:http:get
  https.request(url).end(); // => net.http:node:https:request
  axios.get(url).then(done); // not: axios is a package, and no door: it is read
  get(url); // not: get is from the file ./http, not from the module http
}

function settings(path) {
  const text = readFileSync(path, "utf8"); // => fs.read:node:fs:readFileSync
  save(path + ".bak", text); // => fs.write:node:fs:writeFileSync
  fs.promises.readFile(path); // => fs.read:fs:promises.readFile
  const read = fs.readFileSync; // not: named and not called, and the door is not one by a mention
  return [text, read];
}

function build(dir) {
  const child = run("make", ["-C", dir]); // => proc:child_process:spawn
  child.on("exit", () => {});
  return child;
}

function digest(text) {
  const hash = crypto.createHash("sha256"); // => crypto.digest:crypto:createHash
  hash.update(text);
  return hash.digest("hex"); // not: digest is a method of what createHash handed back
}

function token() {
  const secret = env.TOKEN_SECRET; // => env:node:process:env
  return crypto.randomBytes(16).toString("hex") + secret; // => random.secure:crypto:randomBytes
}

module.exports = { page, settings, build, digest, token };
