// A small notes service, written to be wrong.
//
// What a request brings reaches SQL, a shell, a file's path, and a
// template unchecked. A fixture for drift's flow tests: never run it.
const express = require('express');
const { exec } = require('child_process');
const path = require('path');

const db = require('./db');
const { renderPage } = require('./views');

const app = express();
app.use(express.json());

app.get('/notes', (req, res) => {
  const owner = req.query.owner;
  db.notesFor(owner, (rows) => res.json(rows));
});

app.get('/notes/search', async (req, res) => {
  const rows = await db.search(req.query.q);
  res.send(renderPage(req.query.q, rows));
});

app.post('/export', function (req, res) {
  const file = path.join('/var/reports', req.body.name);
  res.sendFile(file);
});

app.get('/ping', (req, res) => {
  exec('ping -c 1 ' + req.query.host, (error, stdout) => {
    res.send(stdout);
  });
});

app.get('/health', (req, res) => {
  db.count((n) => res.json({ ok: true, notes: n }));
});

app.listen(3000);
