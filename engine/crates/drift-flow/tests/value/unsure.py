from settings import DEFAULTS


class Cache:
    def flush(self):
        db.save(self.pending)


def defaults():
    db.save(DEFAULTS)


def on_row(row):
    db.save(row)


rows.map(on_row)
