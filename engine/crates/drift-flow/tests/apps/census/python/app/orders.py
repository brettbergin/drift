from app.security import crypto


def place(db, order):
    db.save_order(crypto.seal(order.card))


def refund(db, order):
    db.save_refund(crypto.seal(order.account))
