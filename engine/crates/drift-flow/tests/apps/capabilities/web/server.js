const http = require("http");

function call(url) {
  return http.get(url);
}

function port() {
  return process.env.PORT;
}

function start() {
  console.log("listening on", port());
  return call("http://localhost/ready");
}

module.exports = { call, port, start };
