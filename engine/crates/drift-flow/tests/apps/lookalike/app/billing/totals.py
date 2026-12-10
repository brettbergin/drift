from decimal import ROUND_HALF_UP, Decimal


def rounded_total(total, digits=2):
    precision = Decimal(1).scaleb(-digits)
    result = Decimal(str(total)).quantize(precision, rounding=ROUND_HALF_UP)
    return result


def summed(rows):
    return round_money(sum(row.amount for row in rows))
