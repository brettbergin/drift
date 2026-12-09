function unsealed(row) {
  db.save(row);
}
function sealed(row) {
  db.save(encrypt(row));
}
function literal() {
  db.save("settings");
}
