const CryptoJS = require('crypto-js');

function exportAll(rows, key) {
  return CryptoJS.AES.encrypt(JSON.stringify(rows), key).toString();
}

module.exports = { exportAll };
