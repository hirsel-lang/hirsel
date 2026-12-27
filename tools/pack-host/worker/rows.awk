# Keep ABI indices stable. Only rows explicitly refused by pack-check may be zero.
BEGIN { FS = "\"" }
NR == FNR {
    if (/^fn unserved\(/) reading = 1
    if (sub(/^fn data_offset\(/, "@private_kernel\npub fn hirsel_core_pack_data_offset(")) {
        sub(/-> u64 {/, "-> u64 noalloc {")
        copying = 1
    }
    if (copying) offset = offset $0 "\n"
    if (/^}/) reading = copying = 0
    if (reading && NF == 3) unserved[$2] = 1
    next
}
/^pub const COUNT:/ { count = $0; sub(/^.*= /, "", count) }
/Row\(symbol:/ {
    name = $2
    if (name in unserved) {
        delete unserved[name]
        rows[n++] = "0"
        next
    }
    if (name ~ /^hirsel_core_(host_io|host_op|telemetry_emit|telemetry_open|telemetry_close|telemetry_add|prepare_session)$/)
        sub(/^hirsel_core_/, "hirsel_core_pack_", name)
    if (name ~ /^(bzero|memmove|memcpy|memset|memcmp|bcmp)$/)
        name = "hirsel_core_pack_" name
    print "extern fn " name "() noalloc"
    rows[n++] = name
}
END {
    if (!n || n != count || offset == "") exit 1
    for (name in unserved) {
        print "unknown pool row: " name > "/dev/stderr"
        exit 1
    }
    printf "%s", offset
    print "const pack_rows: Inline[u64, " n "] = ["
    for (i = 0; i < n; i++) print rows[i] ","
    print "]\n@private_kernel\npub fn hirsel_core_pack_rows() -> u64 noalloc { rt.global(pack_rows) }"
    print "@private_kernel\npub fn hirsel_core_pack_row_count() -> u64 noalloc { " n " }"
}
