function sort_sk(n,    gap, i, j, tmp) {
    gap = int(n / 2)
    while (gap > 0) {
        for (i = gap + 1; i <= n; i++) {
            tmp = sk[i]
            j = i
            while (j > gap && sk[j - gap] > tmp) {
                sk[j] = sk[j - gap]
                j -= gap
            }
            sk[j] = tmp
        }
        gap = int(gap / 2)
    }
}

/^\[2026-/ && $2 == "DEBUG" {
    skipped++
    next
}

$2 ~ /^(ERROR|FATAL)$/ {
    sev[$2]++
    ip_hits += gsub(/[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+/, "<IP>")
}

/user=u[0-9]+/ {
    user_hits += gsub(/user=u[0-9]+/, "user=REDACTED")
}

/msg=timeout_[a-z]+_[0-9]+/ {
    to_hits += sub(/timeout_/, "TO_", $0)
    to_len += length($0)
}

$2 == "ERROR" || $2 == "FATAL" || $2 == "WARN" {
    kept++
    total_len += length($0)
    if (kept <= 20) {
        printf "SAMPLE %d %s\n", kept, $0
    }
}

END {
    n = 0
    for (k in sev) {
        n++
        sk[n] = k
    }
    sort_sk(n)
    for (i = 1; i <= n; i++) {
        k = sk[i]
        printf "SEV %s %d\n", k, sev[k]
    }
    printf "SUMMARY %d %d %d %d %d %d %.0f %.0f\n", NR, skipped + 0, kept + 0, ip_hits + 0, user_hits + 0, to_hits + 0, to_len + 0, total_len + 0
}
