// Databases: the runtime's own, a compiled package that is itself the
// door, and a package written in JavaScript that is read.
import { DatabaseSync } from "node:sqlite";
import Database from "better-sqlite3";
import sqlite3 from "sqlite3";
import { Pool } from "pg";
import * as bcrypt from "bcrypt";

export function builtin(path: string): DatabaseSync {
  return new DatabaseSync(path); // => db:node:sqlite:DatabaseSync
}

export function addon(path: string) {
  return new Database(path); // => db:better-sqlite3:default
}

export function older(path: string) {
  return new sqlite3.Database(path); // => db:sqlite3:Database
}

export function postgres(url: string): Pool {
  return new Pool({ connectionString: url }); // not: pg is written in JavaScript, and no door: it is read
}

export async function password(plain: string): Promise<string> {
  const rounds = Number(process.env["BCRYPT_ROUNDS"] ?? 12); // => env::process.env
  return bcrypt.hash(plain, rounds); // => crypto.kdf:bcrypt:hash
}
