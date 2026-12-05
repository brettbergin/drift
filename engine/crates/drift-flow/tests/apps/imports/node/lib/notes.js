// Notes, in MySQL. Queries are built by joining strings.
const mysql = require('mysql');

const pool = mysql.createPool({ database: 'notes' });

function save(text) {
  return pool.query("insert into notes (body) values ('" + text + "')");
}

function find(term) {
  return pool.query("select body from notes where body like '%" + term + "%'");
}

module.exports = { save, find };
