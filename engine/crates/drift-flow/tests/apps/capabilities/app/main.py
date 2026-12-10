from app.billing import charge, refund
from app.reports import nightly
from app.store import save


def run(account):
    charge(account, 5)
    refund(account)
    save("seen", str(nightly()))
