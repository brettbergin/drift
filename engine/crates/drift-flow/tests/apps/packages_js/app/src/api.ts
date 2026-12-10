import fetchy from 'fetchy';
import * as everything from 'fetchy';
import { get } from 'fetchy';
import esmy, { load, now } from 'esmy';
import { now as tick } from 'esmy/clock';
import { shout } from 'esmy/feature/shout';
const required = require('fetchy');

export function four(url: string): unknown[] {
  return [fetchy(url), everything.get(url), get(url), required.get(url)];
}

export function files(path: string): unknown[] {
  return [esmy(path), load(path), now(), tick(), shout(path)];
}
