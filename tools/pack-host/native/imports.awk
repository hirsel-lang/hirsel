# Inputs: the declarations already in scope, the defined runtime symbols, then the rows.
FNR == 1 { input++ }
input == 1 { if ($1 == "extern" && $2 == "fn") { split($3, head, "("); declared[head[1]] = 1 } next }
input == 2 { available[$NF] = 1; next }
# The module ABI fixes row indices, including inaccessible rows.
/Row\(symbol:/ {
    split($0, part, "\"")
    name = part[2]
    if (name !~ /^(hirsel_core_.*|memcpy|memmove|memset|memcmp)$/) { rows++; next }
    if (name == "hirsel_core_observe_charge" || name == "hirsel_core_data_decode" || name ~ /^hirsel_core_prof_/) { rows++; next }
    if (name ~ /^hirsel_core_(host_at|host_op|host_stat|hostfile_drop|runner_compute|runner_granted|installed_bindings|prepare_fields|host_clock|raise_string|socket_drop|place_link_close|seed_read|serving_entry|args_len|held_new|held_take|held_drop|held_release)$/) {
        sub(/^hirsel_core_/, "hirsel_core_hpr_place_", name)
    } else if (name == "hirsel_core_runner_query") {
        name = "hirsel_core_hpr_place_unregistered"
    } else if (name ~ /^hirsel_core_runner_(transact_.*|fenced_attempt)$/) {
        name = "hirsel_core_hpr_place_no_write"
    } else if ($0 !~ /class: (Pure|Metered|Task)/) {
        rows++
        next
    } else if (name ~ /^hirsel_core_/ && !(name in available)) {
        rows++
        next
    } else if (!(name in declared) && !(name in external)) {
        external[name] = 1
        printf "extern fn %s() noalloc\n", name
    }
    slot[rows++] = name
}
END {
    printf "pub const hirsel_core_hpr_imports: Inline[u64, %d] = [", rows
    for (i = 0; i < rows; i++) printf "%s%s", i ? ", " : "", (i in slot) ? slot[i] : "0"
    print "]"
    printf "pub const hirsel_core_hpr_rows: Inline[u64, 1] = [%d]\n", rows
}
