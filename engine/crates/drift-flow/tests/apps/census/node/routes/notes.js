const { seal } = require('../lib/crypto');

function save(db, note) {
  return db.insert(seal(note.text));
}

function update(db, note) {
  return db.update(note.id, seal(note.text));
}

module.exports = { save, update };
