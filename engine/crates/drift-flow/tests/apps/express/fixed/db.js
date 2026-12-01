// The notes, in MySQL. No query here is handed anything.
const mysql = require('mysql');

const pool = mysql.createPool({ database: 'notes' });

function allNotes(done) {
  pool.query('select owner, body from notes', (error, rows) => done(rows));
}

function count(done) {
  pool.query('select count(*) as n from notes', (error, rows) => done(rows[0].n));
}

module.exports = { allNotes, count };
