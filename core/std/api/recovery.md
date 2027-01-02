# Recovery settings

[API overview](../API.md). [Source](../recovery.hirsel).

`std.recovery` owns the local bucket server's noncurrent-version recovery window
(`recover_days`): default `7` days, minimum `1` day, and maximum `3650` days.

- `DEFAULT_RECOVER_DAYS`, `MIN_RECOVER_DAYS`, `MAX_RECOVER_DAYS`: shared bounds
  and default window in days.
- `check_recover_days(days)`: accepts `1..=3650` and returns `Error(OutOfRange)`
  otherwise.
- `parse_recover_days(text)`: parses base-10 ASCII digits with no sign, prefix,
  or whitespace (`Error(Invalid)` on non-numeric or empty input) and checks
  `1..=3650` (`Error(OutOfRange)`).
