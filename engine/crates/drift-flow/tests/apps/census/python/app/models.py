from utils.fields import encrypt_field


def save_card(db, key, card):
    db.save_card(encrypt_field(key, card))


def save_iban(db, key, iban):
    db.save_iban(encrypt_field(key, iban))
