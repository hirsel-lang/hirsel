BEGIN {
    FS = ","
    W = 32
}

{
    s = $2 + 0
    x = $3 + 0
    c = cnt[s] + 0
    slot = c % W
    key = s ":" slot
    if (c >= W) {
        old = win[key]
        sum[s] -= old
        sum2[s] -= old * old
    }
    win[key] = x
    sum[s] += x
    sum2[s] += x * x
    if (c == 0) {
        ema[s] = x
    } else {
        ema[s] = 0.25 * x + 0.75 * ema[s]
    }
    c++
    cnt[s] = c
    if (c >= W) {
        mean = sum[s] / W
        var = sum2[s] / W - mean * mean
        if (var < 0) {
            var = 0
        }
        sd = sqrt(var)
        if (!seen[s]) {
            min_mean[s] = mean
            max_mean[s] = mean
            max_sd[s] = sd
            seen[s] = 1
        } else {
            if (mean < min_mean[s]) {
                min_mean[s] = mean
            }
            if (mean > max_mean[s]) {
                max_mean[s] = mean
            }
            if (sd > max_sd[s]) {
                max_sd[s] = sd
            }
        }
        if (NR % 5000 == 0) {
            printf "WIN %d %d %.4f %.4f %.4f\n", NR, s, mean, sd, ema[s]
        }
    }
}

END {
    for (s = 0; s < 4; s++) {
        printf "SERIES %d %d %.6f %.6f %.6f %.6f\n", s, cnt[s] + 0, min_mean[s] + 0, max_mean[s] + 0, max_sd[s] + 0, ema[s] + 0
    }
    printf "TOTAL %d\n", NR
}
