// TypeScript: the same doors, with types beside them. Read by drift's
// tests and never run.
import type { IncomingMessage } from "node:http";
import { request as httpsRequest } from "node:https";
import * as fsp from "fs/promises";
import { createHmac, randomInt } from "crypto";
import axios from "axios";
import { fetch } from "./fetch";

interface Reply {
  status: number;
  at: Date;
}

export function post(url: string, body: string): void {
  const out = httpsRequest(url, { method: "POST" }, (answer: IncomingMessage) => { // => net.http:node:https:request
    answer.resume();
  });
  out.end(body);
}

export async function cached(path: string, url: string): Promise<string> {
  const had: string = await fsp.readFile(path, "utf8"); // => fs.read:fs/promises:readFile
  if (had) return had;
  const text = await fetch(url); // not: fetch is from the file ./fetch, not the global
  await fsp.writeFile(path, text); // => fs.write:fs/promises:writeFile
  return text;
}

export function sign(body: string): string {
  const key = process.env.SIGNING_KEY!; // => env::process.env
  const salt = randomInt(1000); // => random.secure:crypto:randomInt
  return createHmac("sha256", key).update(body + salt).digest("hex"); // => crypto.digest:crypto:createHmac
}

export async function status(url: string): Promise<Reply> {
  const answer = await axios.get<Reply>(url); // not: axios is a package, and no door: it is read
  const at: Date = new Date(); // => clock::Date
  const since = new Date(answer.data.at as unknown as string); // not: a Date made from text reads no clock
  return { status: answer.status, at: since < at ? at : since };
}

export class Api {
  constructor(private readonly base: string) {}

  fetch(path: string): Promise<string> {
    return this.request(path); // not: a method of the file's own class
  }

  private request(path: string): Promise<string> {
    return fetch(this.base + path); // not: fetch is from the file ./fetch, not the global
  }
}
