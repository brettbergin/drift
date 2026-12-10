// The folder's own file, named as a built-in is. `require("./http")`
// is this, and not the module http.
function get(url) {
  return fetch(url); // => net.http::fetch
}

function request(url, options) {
  return get(url + "?" + options.query); // not: get is this file's own function
}

module.exports = { get, request };
