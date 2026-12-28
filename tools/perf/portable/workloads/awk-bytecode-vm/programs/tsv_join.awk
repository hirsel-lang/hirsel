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
    FS = "\t"
}

$1 == "D" {
    dim_cat[$2] = $3
    dim_rate[$2] = $4 + 0
    dim_rows++
    next
}

$1 == "F" {
    if ($2 in dim_cat) {
        matched++
        c = dim_cat[$2]
        rev = ($3 + 0) * dim_rate[$2] - ($4 + 0)
        cat_cnt[c]++
        cat_rev[c] += rev
        total_rev += rev
        if (matched <= 20) {
            printf "JOIN %d %s %s %.2f\n", matched, $2, c, rev
        }
    } else {
        missed++
    }
}

END {
    n = 0
    for (k in cat_cnt) {
        n++
        sk[n] = k
    }
    sort_sk(n)
    for (i = 1; i <= n; i++) {
        k = sk[i]
        printf "CAT %s %d %.2f\n", k, cat_cnt[k], cat_rev[k]
    }
    printf "TOTAL %d %d %d %d %.2f\n", NR, dim_rows + 0, matched + 0, missed + 0, total_rev + 0
}
