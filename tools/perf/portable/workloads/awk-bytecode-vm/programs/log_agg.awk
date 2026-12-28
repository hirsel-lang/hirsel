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

{
    k = $2 ":" $3
    cnt[k]++
    lat = $6 + 0
    sz = $7 + 0
    lat_sum[k] += lat
    byte_sum[k] += sz
    if (!(k in max_lat) || lat > max_lat[k]) {
        max_lat[k] = lat
    }
    if ($5 >= 500) {
        err[k]++
        total_err++
    }
    if (lat >= 100) {
        slow[k]++
    }
    by_status[$5]++
    by_method[$4] += sz
    total_bytes += sz
}

END {
    n = 0
    for (k in cnt) {
        n++
        sk[n] = k
    }
    sort_sk(n)
    for (i = 1; i <= n; i++) {
        k = sk[i]
        printf "SVC %s %d %.2f %.2f %d %d %.0f\n", k, cnt[k], lat_sum[k], max_lat[k], err[k] + 0, slow[k] + 0, byte_sum[k]
    }
    n = 0
    for (k in by_status) {
        n++
        sk[n] = k
    }
    sort_sk(n)
    for (i = 1; i <= n; i++) {
        k = sk[i]
        printf "STATUS %s %d\n", k, by_status[k]
    }
    n = 0
    for (k in by_method) {
        n++
        sk[n] = k
    }
    sort_sk(n)
    for (i = 1; i <= n; i++) {
        k = sk[i]
        printf "METHOD %s %.0f\n", k, by_method[k]
    }
    printf "TOTAL %d %d %.0f\n", NR, total_err + 0, total_bytes + 0
}
