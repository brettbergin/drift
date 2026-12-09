from app import crypto


def add_user(repo, user):
    record = crypto.encrypt(user)
    repo.put(record)


def add_note(repo, note):
    repo.put(note)


def add_default(repo):
    repo.put({"kind": "default"})
