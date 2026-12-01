// The notes, in MySQL. Queries are built by joining strings.
const mysql = require('mysql');

const pool = mysql.createPool({ database: 'notes' });

function notesFor(owner, done) {
  pool.query("select body from notes where owner = '" + owner + "'", (error, rows) => done(rows));
}

function search(term) {
  return run("select body from notes where body like '%" + term + "%'");
}

function run(sql) {
  return new Promise((resolve) => pool.query(sql, (error, rows) => resolve(rows)));
}

function count(done) {
  pool.query('select count(*) as n from notes', (error, rows) => done(rows[0].n));
}

module.exports = { notesFor, search, run, count };
