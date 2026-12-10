from decimal import ROUND_HALF_UP, Decimal


def to_cents_value(price, digits=2):
    step = Decimal(1).scaleb(-digits)
    exact = Decimal(str(price))
    return exact.quantize(step, rounding=ROUND_HALF_UP)


def line_count(lines):
    return len(lines)
