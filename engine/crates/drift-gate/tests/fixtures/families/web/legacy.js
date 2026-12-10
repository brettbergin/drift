// Written before the assertions: each a second way, accepted as debt.
const crypto = require('crypto');
const { execSync } = require('child_process');
const https = require('https');

function seal(key, iv, text) {
  return crypto.createCipheriv('aes-256-gcm', key, iv).update(text);
}

function digest(text) {
  return crypto.createHash('sha256').update(text).digest('hex');
}

function nonce() {
  return crypto.randomBytes(16);
}

function run(command) {
  return execSync(command);
}

function fetch(url) {
  return https.get(url);
}

module.exports = { seal, digest, nonce, run, fetch };
