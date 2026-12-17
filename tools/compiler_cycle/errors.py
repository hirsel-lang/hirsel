"""Error types for the compiler-cycle harness."""


class Refused(Exception):
    """The cycle refused an input, identity check, build, or candidate launch."""
