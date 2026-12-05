import os
from typing import Optional

MAX_SIZE = 42

class Greeter:
    """Says hello."""

    def greet(self, name: str) -> Optional[str]:
        # be polite
        if name is None:
            return None
        return f"hello {name}\n" + os.path.join("a", 'b')

print(len("x"), 3.14, True)

def scale(value, MAX_SIZE):
    return value * MAX_SIZE

print(MAX_SIZE)
