async function health() {
  const answer = await fetch("https://example.test/health");
  return answer.ok;
}

module.exports = { health };
