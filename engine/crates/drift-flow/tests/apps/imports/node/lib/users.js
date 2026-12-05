// Users, in the same database. What is written `add` here is `save`
// to whoever requires this.
const mysql = require('mysql');

const pool = mysql.createPool({ database: 'notes' });

function add(name) {
  return pool.query("insert into users (name) values ('" + name + "')");
}

module.exports = { save: add };
