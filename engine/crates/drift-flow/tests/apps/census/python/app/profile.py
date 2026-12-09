from .security.crypto import seal


def set_address(db, user, address):
    db.save_address(user, seal(address))
