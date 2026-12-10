from decimal import ROUND_HALF_UP, Decimal


def round_money(amount, places=2):
    quantum = Decimal(1).scaleb(-places)
    value = Decimal(str(amount))
    return value.quantize(quantum, rounding=ROUND_HALF_UP)
