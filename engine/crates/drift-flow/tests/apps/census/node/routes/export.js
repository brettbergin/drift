// Web Crypto, the global every runtime has, called where it stands.

async function exportAll(rows, key) {
  return crypto.subtle.encrypt({ name: 'AES-GCM', iv: new Uint8Array(12) }, key, new TextEncoder().encode(JSON.stringify(rows)));
}

module.exports = { exportAll };
