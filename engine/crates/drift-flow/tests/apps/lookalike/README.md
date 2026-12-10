# Look-alikes

A folder that does a few things several ways, written to be read by
`tests/lookalike.rs` and never run: nothing here is installed,
started, or imported.

- `app/net/retry.py::get_with_retry` is the way to call out with a
  retry; `app/jobs/sync.py::fetch_again` is the same loop with its
  names changed, around another client. `total_prices` is a loop of
  another kind. `app/jobs/report.py::fetch_report` calls the way, and
  is no look-alike of it.
- `app/money.py::round_money` is money rounding, pointed at;
  `app/billing/invoice.py::to_cents_value` and
  `app/billing/totals.py::rounded_total` round money the same way.
- `app/forms.py::validate_email` is copied into
  `app/billing/signup.py::check_signup_email` with one line changed.
- `app/billing/pay.py::charge` calls `round_money` by its import, and
  `app/billing/totals.py::summed` by its name alone.
- `app/models.py` has getters, which are too small to be anything, and
  constructors that only keep what they are handed, which are alike by
  their nature and not suggested.
- `web/` does the retry in JavaScript twice, beside a loop of another
  kind.
- `app/settings.py::setting` reads the environment: its effects fit
  configuration, so pointing at it makes it that capability's way.
