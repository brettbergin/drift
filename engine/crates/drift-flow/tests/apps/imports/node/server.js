// Routes of a small notes service, written to be wrong.
//
// Several things here are called `save`. Which one a route calls is
// said only by what this file requires. A fixture for drift's flow
// tests: never run it.
const express = require('express');

const notes = require('./lib/notes');
const { save: saveUser } = require('./lib/users');
const { find } = require('./lib/notes');
const audit = require('./lib/audit');

const app = express();

app.post('/notes', (req, res) => {
  notes.save(req.body.text);
  res.end();
});

app.post('/users', (req, res) => {
  saveUser(req.body.name);
  res.end();
});

app.get('/search', (req, res) => {
  res.json(find(req.query.q));
});

app.post('/log', (req, res) => {
  audit(req.body.line);
  res.end();
});

app.listen(3000);
