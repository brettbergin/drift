const got = require('got');
const { sleep } = require('./fetch');

async function loadAgain(address, tries = 3, pause = 500) {
  let failure;
  for (let n = 0; n < tries; n++) {
    try {
      const reply = await got.get(address, { timeout: 10000 });
      return reply.data;
    } catch (problem) {
      failure = problem;
      await sleep(pause * (n + 1));
    }
  }
  throw failure;
}

function sumPrices(items) {
  let total = 0;
  for (const item of items) {
    if (item.active) {
      total += item.price * item.quantity;
    } else {
      total -= item.refund;
    }
  }
  return total;
}

module.exports = { loadAgain, sumPrices };
