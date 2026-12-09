// Modules: each way `import` takes a built-in. Read by drift's tests
// and never run.
import fs from "fs";
import * as dns from "node:dns/promises";
import { request } from "https";
import { readFile as slurp, writeFile } from "node:fs/promises";
import * as crypto from "node:crypto";
import process from "node:process";
import { execFile } from "node:child_process";
import { DatabaseSync } from "node:sqlite";
import fetch from "node-fetch";
import got from "got";

export async function load(path) {
  if (!fs.existsSync(path)) return null; // => fs.read:fs:existsSync
  const text = await slurp(path, "utf8"); // => fs.read:node:fs/promises:readFile
  await writeFile(path + ".seen", ""); // => fs.write:node:fs/promises:writeFile
  return text;
}

export async function where(host) {
  const found = await dns.lookup(host); // => net.dns:node:dns/promises:lookup
  return found.address;
}

export function send(url, body) {
  const out = request(url, { method: "POST" }); // => net.http:https:request
  out.end(body);
  fetch(url); // not: fetch here is the package node-fetch, not the global
  return got.post(url, { body }); // not: got is a package, and no door: it is read
}

export function seal(key, iv, text) {
  const cipher = crypto.createCipheriv("aes-256-gcm", key, iv); // => crypto.cipher:node:crypto:createCipheriv
  const id = crypto.randomUUID(); // => random.secure:node:crypto:randomUUID
  return [id, cipher.update(text)];
}

export function fingerprint(bytes) {
  return crypto.webcrypto.subtle.digest("SHA-256", bytes); // => crypto.digest:node:crypto:webcrypto.subtle.digest
}

export function start() {
  const port = process.env.PORT; // => env:node:process:env
  execFile("node", ["server.js", port]); // => proc:node:child_process:execFile
  process.stdout.write("started\n"); // => stream:node:process:stdout.write
  return new DatabaseSync("app.db"); // => db:node:sqlite:DatabaseSync
}
