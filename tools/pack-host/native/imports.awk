NR == FNR { available[$NF] = 1; next }
# The module ABI fixes row indices, including inaccessible rows.
/Row\(symbol:/ {
    split($0, part, "\"")
    name = part[2]
    if (name !~ /^(hirsel_core_.*|memcpy|memmove|memset|memcmp)$/) { rows++; next }
    if (name == "hirsel_core_observe_charge" || name == "hirsel_core_data_decode" || name ~ /^hirsel_core_prof_/) { rows++; next }
    if (name ~ /^hirsel_core_(host_at|host_op|host_stat|hostfile_drop|runner_compute|runner_granted|installed_bindings|prepare_fields|host_clock|raise_string|socket_drop|place_link_close|seed_read|serving_entry|args_len|held_new|held_take|held_drop|held_release)$/) {
        sub(/^hirsel_core_/, "hpr_place_", name)
    } else if (name == "hirsel_core_runner_query") {
        name = "hpr_place_unregistered"
    } else if (name ~ /^hirsel_core_runner_(transact_.*|fenced_attempt)$/) {
        name = "hpr_place_no_write"
    } else if ($0 !~ /class: (Pure|Metered|Task)/) {
        rows++
        next
    }
    if (name ~ /^hirsel_core_/ && !(name in available)) { rows++; next }
    printf "extern void row_%d(void) __asm__(\"%s\");\n", rows, prefix name
    slot[rows] = 1
    rows++
}
END {
    printf "const unsigned long hpr_imports[%d] = {\n", rows
    for (i = 0; i < rows; i++)
        if (slot[i]) printf "    [%d] = (unsigned long)row_%d,\n", i, i
    print "};"
    printf "const unsigned long hpr_rows = %d;\n", rows
}
