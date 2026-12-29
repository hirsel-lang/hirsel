# Keep ABI indices stable. Only rows explicitly refused by pack-check may be zero.
BEGIN { FS = "\""; nf = 0; ne = 0; n = 0; head_bytes = 0 }
NR == FNR {
    if (/^fn unserved\(/) {
        reading = 1
        next
    }
    if (/^type PlanHead \{/) {
        in_head = 1
        head_type = $0 "\n"
        next
    }
    if (in_head) {
        head_type = head_type $0 "\n"
        if (/^}/) {
            in_head = 0
            next
        }
        line = $0
        gsub(/^[[:space:]]+|[[:space:]]+$/, "", line)
        sub(/,$/, "", line)
        if (line == "" || line ~ /^\/\//) next
        colon = index(line, ":")
        if (colon == 0) {
            print "bad PlanHead field: " line > "/dev/stderr"
            exit 1
        }
        fname = substr(line, 1, colon - 1)
        ftype = substr(line, colon + 1)
        gsub(/^[[:space:]]+|[[:space:]]+$/, "", fname)
        gsub(/^[[:space:]]+|[[:space:]]+$/, "", ftype)
        if (ftype == "u64") {
            fkind = "u64"
            fbytes = 8
        } else if (ftype ~ /^Inline\[u8,[[:space:]]*[0-9]+\]$/) {
            num = ftype
            sub(/^Inline\[u8,[[:space:]]*/, "", num)
            sub(/\]$/, "", num)
            fbytes = num + 0
            if (fbytes == 0 || fbytes % 8 != 0) {
                print "unaligned PlanHead Inline field: " line > "/dev/stderr"
                exit 1
            }
            fkind = "inline"
        } else {
            print "unsupported PlanHead field type: " line > "/dev/stderr"
            exit 1
        }
        field_name[nf] = fname
        field_kind[nf] = fkind
        field_offset[nf] = head_bytes
        head_bytes += fbytes
        nf++
        next
    }
    if (/^fn encode_plan_head\(/) {
        in_encode = 1
        next
    }
    if (in_encode) {
        if (/^}/) {
            in_encode = 0
            next
        }
        line = $0
        if (line ~ /list\.put_word_le\(mut out,[[:space:]]*[A-Za-z0-9_]+\)/) {
            sub(/^.*list\.put_word_le\(mut out,[[:space:]]*/, "", line)
            sub(/\).*$/, "", line)
            enc_name[ne] = line
            enc_kind[ne] = "u64"
            ne++
        } else if (line ~ /list\.append\(mut out,[[:space:]]*inline\.as_list\([A-Za-z0-9_]+\)\)/) {
            sub(/^.*inline\.as_list\(/, "", line)
            sub(/\)\).*$/, "", line)
            enc_name[ne] = line
            enc_kind[ne] = "inline"
            ne++
        }
        next
    }
    if (sub(/^fn data_offset\(/, "@private_kernel\npub fn hirsel_core_pack_data_offset(")) {
        copying = 1
    } else if (sub(/^fn plan_format_version\(/, "@private_kernel\npub fn hirsel_core_pack_plan_format_version(")) {
        copying = 1
        in_version = 1
    } else if (/^fn plan_(grants_offset|bindings_offset|imports_offset|fixups_offset|kept_size|length|fits)\(/) {
        $0 = "@private_kernel\n" $0
        copying = 1
    }
    if (copying) {
        if (in_version && $0 ~ /^[[:space:]]*[0-9]+[[:space:]]*$/) {
            plan_ver = $0
            gsub(/[[:space:]]/, "", plan_ver)
        }
        sub(/-> u64 \{/, "-> u64 noalloc {")
        sub(/-> bool \{/, "-> bool noalloc {")
        shared = shared $0 "\n"
        if (/^}/) {
            copying = 0
            in_version = 0
        }
        next
    }
    if (/^}/) reading = 0
    if (reading && NF == 3) unserved[$2] = 1
    next
}
/^pub const COUNT:/ { count = $0; sub(/^.*= /, "", count) }
/Row\(symbol:/ {
    name = $2
    symbols[n] = name
    if (name in unserved) {
        delete unserved[name]
        rows[n++] = "0"
        next
    }
    if (name ~ /^hirsel_core_(host_io|host_op|telemetry_emit|telemetry_open|telemetry_close|telemetry_add|prepare_session)$/)
        sub(/^hirsel_core_/, "hirsel_core_pack_", name)
    if (name ~ /^(bzero|memmove|memcpy|memset|memcmp|bcmp)$/)
        name = "hirsel_core_pack_" name
    if (name == "hs_ct_barrier") name = "hirsel_core_hs_ct_barrier"
    externs = externs "extern fn " name "() noalloc\n"
    rows[n++] = name
}
END {
    if (!n || n != count || shared == "" || !nf || plan_ver == "") exit 1
    for (name in unserved) {
        print "unknown pool row: " name > "/dev/stderr"
        exit 1
    }
    if (ne != nf) {
        print "PlanHead field count (" nf ") != encode_plan_head (" ne ")" > "/dev/stderr"
        exit 1
    }
    for (i = 0; i < nf; i++) {
        if (enc_name[i] != field_name[i] || enc_kind[i] != field_kind[i]) {
            print "PlanHead mismatch at field " i ": " field_name[i] " vs " enc_name[i] > "/dev/stderr"
            exit 1
        }
    }
    if (c_header) {
        print "#define PLAN_ROWS " n
        print "#define PLAN_VERSION " plan_ver "ULL"
        print "#define PLAN_HEAD_SIZE " head_bytes
        print "enum {"
        for (i = 0; i < nf; i++) {
            print "    PLAN_WORD_" field_name[i] " = " (field_offset[i] / 8) ","
        }
        for (i = 0; i < n; i++) {
            print "    PLAN_ROW_" symbols[i] " = " i ","
        }
        print "};"
        exit 0
    }
    printf "%s", externs
    printf "%s", head_type
    printf "%s", shared
    print "@private_kernel"
    print "pub fn hirsel_core_pack_plan_head_size() -> u64 noalloc { bytes[PlanHead] }"
    for (i = 0; i < nf; i++) {
        fname = field_name[i]
        print "@private_kernel"
        if (field_kind[i] == "u64") {
            print "pub fn hirsel_core_pack_plan_" fname "(plan: u64) -> u64 noalloc { rt.borrow(PlanHead, plan)." fname " }"
        } else {
            print "pub fn hirsel_core_pack_plan_" fname "(plan: u64) -> u64 noalloc { plan + rt.offset_of(PlanHead, " fname ") }"
        }
    }
    print "@private_kernel"
    print "pub fn hirsel_core_pack_plan_grants_ptr(plan: u64) -> u64 noalloc { plan + plan_grants_offset(bytes[PlanHead]) }"
    print "@private_kernel"
    print "pub fn hirsel_core_pack_plan_bindings_ptr(plan: u64) -> u64 noalloc { plan + plan_bindings_offset(bytes[PlanHead], rt.borrow(PlanHead, plan).grants) }"
    print "@private_kernel"
    print "pub fn hirsel_core_pack_plan_imports_ptr(plan: u64) -> u64 noalloc { let h = rt.borrow(PlanHead, plan); plan + plan_imports_offset(bytes[PlanHead], h.grants, h.bindings) }"
    print "@private_kernel"
    print "pub fn hirsel_core_pack_plan_fixups_ptr(plan: u64) -> u64 noalloc { let h = rt.borrow(PlanHead, plan); plan + plan_fixups_offset(bytes[PlanHead], h.grants, h.bindings, h.imports) }"
    print "@private_kernel"
    print "pub fn hirsel_core_pack_plan_kept(plan: u64) -> u64 noalloc { let h = rt.borrow(PlanHead, plan); plan_kept_size(bytes[PlanHead], h.grants, h.bindings, h.imports, h.fixups) }"
    print "@private_kernel"
    print "pub fn hirsel_core_pack_plan_fits(head: u64, n: u64, slots: u64, inline_text: bool) -> bool noalloc { let h = rt.borrow(PlanHead, head); plan_fits(n, bytes[PlanHead], h.grants, h.bindings, h.imports, h.fixups, h.text, h.data, slots, inline_text) }"
    print "const pack_rows: Inline[u64, " n "] = ["
    for (i = 0; i < n; i++) print rows[i] ","
    print "]\n@private_kernel\npub fn hirsel_core_pack_rows() -> u64 noalloc { rt.global(pack_rows) }"
    print "@private_kernel\npub fn hirsel_core_pack_row_count() -> u64 noalloc { " n " }"
}
