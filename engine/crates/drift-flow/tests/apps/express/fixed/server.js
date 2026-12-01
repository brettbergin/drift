// The notes service with the dangerous calls taken out.
//
// Every route still reads its request. None hands what it read to SQL,
// a shell, a file's path, or a template: the notes are fetched first
// and picked through here, pages are made from a template on disk, and
// the two routes that had no safe way to do what they did say so
// instead. A fixture for drift's flow tests: never run it.
const express = require('express');

const db = require('./db');

const app = express();
app.use(express.json());

const KNOWN_HOSTS = ['localhost', 'db.internal'];

app.get('/notes', (req, res) => {
  db.allNotes((rows) => {
    const owner = req.query.owner;
    res.json(rows.filter((row) => row.owner === owner));
  });
});

app.get('/notes/search', (req, res) => {
  db.allNotes((rows) => {
    const term = String(req.query.q);
    res.render('results', { term, rows: rows.filter((row) => row.body.includes(term)) });
  });
});

app.post('/export', function (req, res) {
  res.status(410).json({ error: 'reports are made by the nightly job', asked: req.body.name });
});

app.get('/ping', (req, res) => {
  res.json({ known: KNOWN_HOSTS.includes(req.query.host) });
});

app.get('/health', (req, res) => {
  db.count((n) => res.json({ ok: true, notes: n }));
});

app.listen(3000);
