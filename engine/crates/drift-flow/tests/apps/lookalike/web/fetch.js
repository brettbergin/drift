const axios = require('axios');

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function getWithRetry(url, attempts = 3, delay = 500) {
  let lastError;
  for (let attempt = 0; attempt < attempts; attempt++) {
    try {
      const response = await axios.get(url, { timeout: 10000 });
      return response.data;
    } catch (error) {
      lastError = error;
      await sleep(delay * (attempt + 1));
    }
  }
  throw lastError;
}

module.exports = { getWithRetry, sleep };
