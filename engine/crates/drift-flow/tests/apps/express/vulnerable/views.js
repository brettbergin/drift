// Pages, made from strings.
const ejs = require('ejs');

function renderPage(term, rows) {
  return ejs.render('<h1>Results for ' + term + '</h1><%= rows.length %>', { rows });
}

module.exports = { renderPage };
