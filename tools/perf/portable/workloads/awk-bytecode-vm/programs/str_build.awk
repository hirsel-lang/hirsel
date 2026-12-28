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

BEGIN {
    FS = "|"
}

{
    r = $6 + 0
    m = $7
    acc = ""
    for (i = 1; i <= r; i++) {
        part = $2
        for (j = 1; j <= 4; j++) {
            if (j == 1) {
                seg = toupper(substr($3, 1, 4))
            } else if (j == 2) {
                seg = tolower(substr($4, 2, 4))
            } else if (j == 3) {
                seg = substr($5, 1, 3)
            } else {
                seg = sprintf("%02d", i * 4 + j)
            }
            part = part "-" seg
        }
        if (i > 1) {
            acc = acc ";" part
        } else {
            acc = part
        }
    }
    len = length(acc)
    hit = index(acc, "AA") > 0 ? 1 : 0
    mode_cnt[m]++
    mode_bytes[m] += len
    mode_hits[m] += hit
    total_bytes += len
    total_hits += hit
    if (NR <= 15) {
        printf "BUILD %s %d %d %s\n", $1, len, hit, acc
    }
}

END {
    n = 0
    for (k in mode_cnt) {
        n++
        sk[n] = k
    }
    sort_sk(n)
    for (i = 1; i <= n; i++) {
        k = sk[i]
        printf "MODE %s %d %.0f %d\n", k, mode_cnt[k], mode_bytes[k], mode_hits[k] + 0
    }
    printf "TOTAL %d %.0f %d\n", NR, total_bytes + 0, total_hits + 0
}
