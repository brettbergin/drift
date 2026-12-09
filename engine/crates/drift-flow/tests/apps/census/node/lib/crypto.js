const crypto = require('crypto');

const KEY = Buffer.from(process.env.APP_KEY, 'hex');

function seal(text) {
  const iv = Buffer.alloc(12);
  const cipher = crypto.createCipheriv('aes-256-gcm', KEY, iv);
  return Buffer.concat([cipher.update(text), cipher.final()]);
}

module.exports = { seal };
