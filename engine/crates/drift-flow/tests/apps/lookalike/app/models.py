class User:
    def __init__(self, name, email):
        self._name = name
        self._email = email

    def name(self):
        return self._name

    def email(self):
        return self._email


class Team:
    def name(self):
        return self._name


class Invoice:
    def __init__(self, number, customer, lines, created, state):
        self.number = number
        self.customer = customer
        self.lines = lines
        self.created = created
        self.state = state


class Shipment:
    def __init__(self, carrier, customer, parcels, created, state):
        self.carrier = carrier
        self.customer = customer
        self.parcels = parcels
        self.created = created
        self.state = state
