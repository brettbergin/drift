const fs = require('node:fs');
const fetchy = require('fetchy');
const { Client } = require('fetchy');
const env = require('@acme/env');
const wrapfetch = require('wrapfetch');
const logger = require('logger');
const tidy = require('tidy');
const fasthash = require('fasthash');
const nativeonly = require('nativeonly');
const minibundle = require('minibundle');
const vendored = require('vendored');
const absent = require('absent');
const util = require('./util');

function sync(url) {
  const page = fetchy(url);
  const client = new Client();
  return [page, client, fetchy.get(url)];
}

function settings() {
  env.set('MODE', env.load('MODE'));
  return fs.readFileSync('settings.json');
}

function relay(url) {
  return [wrapfetch.pull(url), wrapfetch.label(url), wrapfetch.note(url), logger.log(url)];
}

function pure(text) {
  const store = new tidy.Store();
  return [tidy.pad(text, 4), tidy.trim(text), store, fetchy.quote(text)];
}

function native(text) {
  return [fasthash.hash(text), fasthash.version(), nativeonly.run(text)];
}

function bundled(host) {
  return [minibundle.go(host), minibundle.ping(host)];
}

function elsewhere(task) {
  return [vendored.spawn(), absent.call(), util.clean(task), fetchy.later(task)];
}

module.exports = { sync, settings, relay, pure, native, bundled, elsewhere };
