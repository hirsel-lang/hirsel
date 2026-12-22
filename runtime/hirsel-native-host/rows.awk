# The compiler owns row numbers. A missing definition has no address.
NR == FNR { exports[$1] = 1; next }
/Row\(symbol: "/ {
    sym = $2
    slot = "0"
    if ($3 ~ /class: (Pure|Metered|Task)\)/) {
        if (sym == "hirsel_core_data_decode") {
            decode = n
            decodes++
        } else if (exports[sym] || sym ~ /^(bcmp|bzero|memcmp|memcpy|memmove|memset|round|roundf)$/) {
            slot = sym
            if (sym != "hirsel_core_sha256_blocks") print "extern fn " sym "() noalloc"
        }
    }
    slots[n++] = slot
}
END {
    if (n != 534 || decodes != 1) exit 1
    print "const decode_row: u64 = " decode
    print "const addresses: Inline[u64," n "] = ["
    for (i = 0; i < n; ++i) print "    " slots[i] ","
    print "]"
}
