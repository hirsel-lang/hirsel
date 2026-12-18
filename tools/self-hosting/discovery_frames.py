import struct


def words(*values):
    return struct.pack(f"<{len(values)}Q", *values)


def fields(*values):
    return b"".join(words(len(value)) + value for value in values)


def str_list(*values):
    return words(len(values)) + fields(*values)


def opt_field(value):
    return b"\0" if value is None else b"\1" + fields(value)


def exercise_discovery(observe):
    # docs/commands.rs rank_local sends every module and its symbols in one op 11.
    grants = str_list(*b"Dir Net Clock Random Stdout Stderr Stdin Env Process Tasks Args Secret Foreign "
                      b"Exec Cred Compiler Loader Places Seed Telemetry TelemetrySource Hub ChildCall Cores Handover".split())

    def record(identity, title, signature=None):
        return (fields(identity, b"library", title, b"") + opt_field(signature)
                + words(0, 0))  # keywords, headings

    pure = b"\0" + words(0)
    net, read = b"\1" + str_list(b"Net"), str_list(b"fn read(\\u{1b})")
    one = (record(b"std/first", b"first") + fields(b"std@1", b"first") + b"\1" + words(2)
           + record(b"std/first/open", b"open", b"fn open()") + b"\1" + net
           + record(b"std/first/close", b"close", b"fn close()") + b"\1" + pure)
    two = (record(b"std/open", b"open") + fields(b"std@1", b"open") + b"\1" + words(1)
           + record(b"std/open/read", b"read", "pub fn\u3000read(\x1b)".encode()) + b"\1" + pure)
    modules = words(3) + one + two + one

    def rank(query, symbols, limit, filters, expected):
        frame = b"\x0b" + fields(query) + bytes([symbols]) + words(limit) + grants + filters + modules
        observe(frame, expected, "docs_library")

    # Exact module before discounted symbol, duplicate suppressed, authority combined, exports compacted.
    rank(b"open", False, 3, bytes(4), words(2, 1, 0) + pure + read + words(0, 0) + net + str_list(b"fn open()", b"fn close()"))
    rank(b"open", False, 1, bytes(4), words(1, 1, 0) + pure + read)
    rank(b"close", True, 3, b"\1" + fields(b"std") + b"\1\0\0", words(1, 0, 1) + pure + words(0))
    rank(b"open", True, 3, b"\0\0\1" + fields(b"Net") + b"\1" + str_list(b"Dir"), words(0))
