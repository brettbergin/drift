function create(req) {
  const row = req.body;
  db.save(encrypt(row));
}
function update(req) {
  const row = req.body;
  const sealed = encrypt(row);
  db.save(sealed);
}
function remove(req) {
  const row = req.body;
  encrypt(other);
  db.save(row);
}
