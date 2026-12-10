def check_signup_email(value):
    if not isinstance(value, str):
        raise ValueError("must be text")
    value = value.strip()
    if len(value) > 320:
        raise ValueError("too long")
    if "@" not in value:
        raise ValueError("needs an @")
    local, _, domain = value.partition("@")
    if not local or "." not in domain:
        raise ValueError("not an address")
    return value.lower()
