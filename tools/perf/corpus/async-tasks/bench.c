#define _GNU_SOURCE
#include <errno.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

#define MAX_KERNELS 128
#define MAX_CPUS 64

typedef struct {
    char name[96];
    int cores;
    unsigned long long default_rounds;
    int held_out;
} Kernel;

typedef struct {
    unsigned long long elapsed_ns;
    unsigned long long ops;
    unsigned long long digest;
    int has_lat;
    unsigned long long p50_ns;
    unsigned long long p99_ns;
    unsigned long long p999_ns;
    unsigned long long cycles_u;
    unsigned long long cycles_k;
    unsigned long long cycles_total;
    unsigned long long instructions_u;
    unsigned long long ctx_switches;
    unsigned long long futex_calls;
    long max_rss_kb;
    int valid;
} Sample;

typedef struct {
    Kernel k;
    Sample eng[3];
    int digest_ok;
    double time_ratio;
    double cyc_ratio;
} RowResult;

static const uint32_t K256[64] = {
    0x428a2f98u,0x71374491u,0xb5c0fbcfu,0xe9b5dba5u,0x3956c25bu,0x59f111f1u,0x923f82a4u,0xab1c5ed5u,
    0xd807aa98u,0x12835b01u,0x243185beu,0x550c7dc3u,0x72be5d74u,0x80deb1feu,0x9bdc06a7u,0xc19bf174u,
    0xe49b69c1u,0xefbe4786u,0x0fc19dc6u,0x240ca1ccu,0x2de92c6fu,0x4a7484aau,0x5cb0a9dcu,0x76f988dau,
    0x983e5152u,0xa831c66du,0xb00327c8u,0xbf597fc7u,0xc6e00bf3u,0xd5a79147u,0x06ca6351u,0x14292967u,
    0x27b70a85u,0x2e1b2138u,0x4d2c6dfcu,0x53380d13u,0x650a7354u,0x766a0abbu,0x81c2c92eu,0x92722c85u,
    0xa2bfe8a1u,0xa81a664bu,0xc24b8b70u,0xc76c51a3u,0xd192e819u,0xd6990624u,0xf40e3585u,0x106aa070u,
    0x19a4c116u,0x1e376c08u,0x2748774cu,0x34b0bcb5u,0x391c0cb3u,0x4ed8aa4au,0x5b9cca4fu,0x682e6ff3u,
    0x748f82eeu,0x78a5636fu,0x84c87814u,0x8cc70208u,0x90befffa,0xa4506cebu,0xbef9a3f7u,0xc67178f2u
};

static inline uint32_t rotr32(uint32_t x, unsigned n) { return (x >> n) | (x << (32 - n)); }

static int sha256_last_hex_even(const char *s) {
    size_t len = strlen(s);
    uint8_t buf[256];
    if (len + 9 > sizeof(buf)) {
        fprintf(stderr, "kernel name too long for sha256\n");
        exit(1);
    }
    memset(buf, 0, sizeof(buf));
    memcpy(buf, s, len);
    buf[len] = 0x80;
    size_t blocks = (len + 9 <= 64) ? 1 : 2;
    uint64_t bitlen = (uint64_t)len * 8;
    for (int i = 0; i < 8; i++) {
        buf[blocks * 64 - 1 - i] = (uint8_t)(bitlen >> (8 * i));
    }
    uint32_t h[8] = {
        0x6a09e667u,0xbb67ae85u,0x3c6ef372u,0xa54ff53au,
        0x510e527fu,0x9b05688cu,0x1f83d9abu,0x5be0cd19u
    };
    for (size_t b = 0; b < blocks; b++) {
        uint32_t w[64];
        for (int i = 0; i < 16; i++) {
            const uint8_t *p = buf + b * 64 + i * 4;
            w[i] = ((uint32_t)p[0] << 24) | ((uint32_t)p[1] << 16) | ((uint32_t)p[2] << 8) | p[3];
        }
        for (int i = 16; i < 64; i++) {
            uint32_t s0 = rotr32(w[i-15], 7) ^ rotr32(w[i-15], 18) ^ (w[i-15] >> 3);
            uint32_t s1 = rotr32(w[i-2], 17) ^ rotr32(w[i-2], 19) ^ (w[i-2] >> 10);
            w[i] = w[i-16] + s0 + w[i-7] + s1;
        }
        uint32_t a=h[0],bb=h[1],c=h[2],d=h[3],e=h[4],f=h[5],g=h[6],hh=h[7];
        for (int i = 0; i < 64; i++) {
            uint32_t S1 = rotr32(e, 6) ^ rotr32(e, 11) ^ rotr32(e, 25);
            uint32_t ch = (e & f) ^ ((~e) & g);
            uint32_t t1 = hh + S1 + ch + K256[i] + w[i];
            uint32_t S0 = rotr32(a, 2) ^ rotr32(a, 13) ^ rotr32(a, 22);
            uint32_t maj = (a & bb) ^ (a & c) ^ (bb & c);
            uint32_t t2 = S0 + maj;
            hh = g; g = f; f = e; e = d + t1;
            d = c; c = bb; bb = a; a = t1 + t2;
        }
        h[0]+=a; h[1]+=bb; h[2]+=c; h[3]+=d; h[4]+=e; h[5]+=f; h[6]+=g; h[7]+=hh;
    }
    return ((h[7] & 0xfu) % 2u) == 0u;
}

static int run_capture(char *const argv[], char *out, size_t out_sz, char *err, size_t err_sz, long *max_rss_kb) {
    int op[2], ep[2];
    if (pipe(op) != 0 || pipe(ep) != 0) return -1;
    pid_t pid = fork();
    if (pid < 0) return -1;
    if (pid == 0) {
        dup2(op[1], STDOUT_FILENO);
        dup2(ep[1], STDERR_FILENO);
        close(op[0]); close(op[1]);
        close(ep[0]); close(ep[1]);
        execvp(argv[0], argv);
        _exit(127);
    }
    close(op[1]);
    close(ep[1]);
    size_t oi = 0, ei = 0;
    ssize_t n;
    while ((n = read(op[0], out + oi, out_sz - 1 - oi)) > 0) oi += (size_t)n;
    out[oi] = '\0';
    while ((n = read(ep[0], err + ei, err_sz - 1 - ei)) > 0) ei += (size_t)n;
    err[ei] = '\0';
    close(op[0]);
    close(ep[0]);
    int status = 0;
    struct rusage ru;
    memset(&ru, 0, sizeof(ru));
    if (wait4(pid, &status, 0, &ru) < 0) return -1;
    if (max_rss_kb) *max_rss_kb = ru.ru_maxrss;
    if (!WIFEXITED(status) || WEXITSTATUS(status) != 0) return -1;
    return 0;
}

static int read_list(const char *bin, Kernel *ks, int max_k) {
    char *argv[] = {(char *)bin, "list", NULL};
    char out[16384], err[4096];
    if (run_capture(argv, out, sizeof(out), err, sizeof(err), NULL) != 0) {
        fprintf(stderr, "failed list on %s: %s\n", bin, err);
        return -1;
    }
    int n = 0;
    char *save = NULL;
    for (char *line = strtok_r(out, "\n", &save); line; line = strtok_r(NULL, "\n", &save)) {
        if (!*line) continue;
        if (n >= max_k) return -1;
        if (sscanf(line, "%95[^\t]\t%d\t%llu", ks[n].name, &ks[n].cores, &ks[n].default_rounds) != 3) {
            fprintf(stderr, "bad list line from %s: %s\n", bin, line);
            return -1;
        }
        ks[n].held_out = sha256_last_hex_even(ks[n].name);
        n++;
    }
    return n;
}

static void parse_perf_csv(const char *err, Sample *s) {
    char buf[8192];
    strncpy(buf, err, sizeof(buf) - 1);
    buf[sizeof(buf) - 1] = '\0';
    char *save = NULL;
    for (char *line = strtok_r(buf, "\n", &save); line; line = strtok_r(NULL, "\n", &save)) {
        char *c1 = strchr(line, ',');
        if (!c1) continue;
        *c1 = '\0';
        char *c2 = strchr(c1 + 1, ',');
        if (!c2) continue;
        char *ev = c2 + 1;
        char *c3 = strchr(ev, ',');
        if (c3) *c3 = '\0';
        if (line[0] < '0' || line[0] > '9') continue;
        unsigned long long val = strtoull(line, NULL, 10);
        if (strstr(ev, "cycles:u") || strstr(ev, "cycles/u")) s->cycles_u += val;
        else if (strstr(ev, "cycles:k") || strstr(ev, "cycles/k")) s->cycles_k += val;
        else if (strcmp(ev, "cycles") == 0 || strstr(ev, "/cycles/")) s->cycles_total += val;
        else if (strstr(ev, "instructions")) s->instructions_u += val;
        else if (strstr(ev, "context-switches")) s->ctx_switches += val;
    }
    if (s->cycles_total == 0 && (s->cycles_u > 0 || s->cycles_k > 0)) {
        s->cycles_total = s->cycles_u + s->cycles_k;
    }
}

static int parse_bench_line(const char *out, const char *want_name, int want_cores, Sample *s) {
    char name[96], p50s[32], p99s[32], p999s[32];
    int cores = 0;
    if (sscanf(out, "%95[^\t]\t%d\t%llu\t%llu\t%llu\t%31[^\t]\t%31[^\t]\t%31[^\n]",
               name, &cores, &s->elapsed_ns, &s->ops, &s->digest, p50s, p99s, p999s) != 8) {
        return -1;
    }
    if (strcmp(name, want_name) != 0 || cores != want_cores) return -1;
    if (strcmp(p50s, "-") != 0) {
        s->has_lat = 1;
        s->p50_ns = strtoull(p50s, NULL, 10);
        s->p99_ns = strtoull(p99s, NULL, 10);
        s->p999_ns = strtoull(p999s, NULL, 10);
    } else {
        s->has_lat = 0;
    }
    return 0;
}

static unsigned long long parse_strace_futex(const char *err) {
    char buf[8192];
    strncpy(buf, err, sizeof(buf) - 1);
    buf[sizeof(buf) - 1] = '\0';
    char *save = NULL;
    for (char *line = strtok_r(buf, "\n", &save); line; line = strtok_r(NULL, "\n", &save)) {
        if (strstr(line, "futex")) {
            double pct = 0.0, secs = 0.0;
            unsigned long long usecs = 0, calls = 0;
            if (sscanf(line, " %lf %lf %llu %llu", &pct, &secs, &usecs, &calls) == 4) {
                return calls;
            }
        }
    }
    return 0;
}

static void format_cpu_slice(const int *cpus, int n, char *dst, size_t dst_sz) {
    size_t pos = 0;
    for (int i = 0; i < n; i++) {
        pos += (size_t)snprintf(dst + pos, dst_sz - pos, "%s%d", i ? "," : "", cpus[i]);
    }
}

static int cmp_row_desc(const void *a, const void *b) {
    const RowResult *ra = (const RowResult *)a;
    const RowResult *rb = (const RowResult *)b;
    if (ra->time_ratio < rb->time_ratio) return 1;
    if (ra->time_ratio > rb->time_ratio) return -1;
    return strcmp(ra->k.name, rb->k.name);
}

int main(int argc, char **argv) {
    const char *bins[3] = {NULL, NULL, NULL};
    const char *eng_names[3] = {"Hirsel", "Tokio", "Go"};
    const char *cpu_str = NULL;
    const char *out_dir = NULL;
    unsigned long long scale = 1;
    int samples = 3;
    int do_futex = 0;

    for (int i = 1; i < argc; i++) {
        if (strcmp(argv[i], "--hirsel") == 0 && i + 1 < argc) bins[0] = argv[++i];
        else if (strcmp(argv[i], "--tokio") == 0 && i + 1 < argc) bins[1] = argv[++i];
        else if (strcmp(argv[i], "--go") == 0 && i + 1 < argc) bins[2] = argv[++i];
        else if (strcmp(argv[i], "--cpus") == 0 && i + 1 < argc) cpu_str = argv[++i];
        else if (strcmp(argv[i], "--out") == 0 && i + 1 < argc) out_dir = argv[++i];
        else if (strcmp(argv[i], "--scale") == 0 && i + 1 < argc) scale = strtoull(argv[++i], NULL, 10);
        else if (strcmp(argv[i], "--samples") == 0 && i + 1 < argc) samples = atoi(argv[++i]);
        else if (strcmp(argv[i], "--futex") == 0) do_futex = 1;
        else {
            fprintf(stderr, "unknown arg: %s\n", argv[i]);
            return 2;
        }
    }
    if (!bins[0] || !bins[1] || !bins[2] || !cpu_str || !out_dir || scale == 0 || samples < 1) {
        fprintf(stderr, "usage: bench --hirsel BIN --tokio BIN --go BIN --cpus LIST --out DIR [--scale N] [--samples N] [--futex]\n");
        return 2;
    }

    int cpus[MAX_CPUS];
    int n_cpus = 0;
    char cpu_copy[256];
    strncpy(cpu_copy, cpu_str, sizeof(cpu_copy) - 1);
    cpu_copy[sizeof(cpu_copy) - 1] = '\0';
    char *save = NULL;
    for (char *tok = strtok_r(cpu_copy, ",", &save); tok && n_cpus < MAX_CPUS; tok = strtok_r(NULL, ",", &save)) {
        cpus[n_cpus++] = atoi(tok);
    }
    if (n_cpus < 1) {
        fprintf(stderr, "empty --cpus\n");
        return 2;
    }

    Kernel lists[3][MAX_KERNELS];
    int counts[3];
    for (int e = 0; e < 3; e++) {
        counts[e] = read_list(bins[e], lists[e], MAX_KERNELS);
        if (counts[e] <= 0) return 1;
    }
    if (counts[0] != counts[1] || counts[0] != counts[2]) {
        fprintf(stderr, "kernel list length mismatch\n");
        return 1;
    }
    int n_kernels = counts[0];
    for (int i = 0; i < n_kernels; i++) {
        for (int e = 1; e < 3; e++) {
            if (strcmp(lists[0][i].name, lists[e][i].name) != 0 ||
                lists[0][i].cores != lists[e][i].cores ||
                lists[0][i].default_rounds != lists[e][i].default_rounds) {
                fprintf(stderr, "kernel list mismatch at %d\n", i);
                return 1;
            }
        }
        if (lists[0][i].cores > n_cpus) {
            fprintf(stderr, "kernel %s needs %d cores, only %d given\n", lists[0][i].name, lists[0][i].cores, n_cpus);
            return 1;
        }
    }

    mkdir(out_dir, 0755);
    char raw_path[512], gaps_path[512];
    snprintf(raw_path, sizeof(raw_path), "%s/raw.tsv", out_dir);
    snprintf(gaps_path, sizeof(gaps_path), "%s/gaps.tsv", out_dir);
    FILE *raw_f = fopen(raw_path, "w");
    if (!raw_f) { perror("raw.tsv"); return 1; }
    fprintf(raw_f, "kernel\tcores\theld_out\tengine\telapsed_ns\tns_per_op\tcycles_u\tcycles_k\tcycles_total\tinstructions_u\tctx_switches\tfutex_calls\tmax_rss_kb\tp50_ns\tp99_ns\tp999_ns\tdigest\n");

    RowResult results[MAX_KERNELS];
    int all_digests_ok = 1;

    for (int i = 0; i < n_kernels; i++) {
        Kernel k = lists[0][i];
        results[i].k = k;
        results[i].digest_ok = 1;
        char core_mask[128], rbuf[32];
        format_cpu_slice(cpus, k.cores, core_mask, sizeof(core_mask));
        unsigned long long rounds = k.default_rounds * scale;
        snprintf(rbuf, sizeof(rbuf), "%llu", rounds);

        Sample best[3];
        memset(best, 0, sizeof(best));
        unsigned long long ref_digest = 0;
        int have_ref = 0;

        for (int s = 0; s < samples; s++) {
            for (int off = 0; off < 3; off++) {
                int e = (s + off) % 3;
                char *pargv[] = {
                    "taskset", "-c", core_mask,
                    "perf", "stat", "-x,",
                    "-e", "cycles:u,cycles:k,cycles,instructions:u,context-switches",
                    "--", (char *)bins[e], rbuf, k.name, NULL
                };
                char out[4096], err[8192];
                Sample cur;
                memset(&cur, 0, sizeof(cur));
                if (run_capture(pargv, out, sizeof(out), err, sizeof(err), NULL) != 0) {
                    fprintf(stderr, "perf run failed for %s %s: %s\n", eng_names[e], k.name, err);
                    return 1;
                }
                if (parse_bench_line(out, k.name, k.cores, &cur) != 0) {
                    fprintf(stderr, "bad output for %s %s: %s\n", eng_names[e], k.name, out);
                    return 1;
                }
                parse_perf_csv(err, &cur);
                cur.valid = 1;
                if (!have_ref) { ref_digest = cur.digest; have_ref = 1; }
                else if (cur.digest != ref_digest) {
                    results[i].digest_ok = 0;
                    all_digests_ok = 0;
                    fprintf(stderr, "DIGEST MISMATCH on %s (%s): got %llu want %llu\n",
                            k.name, eng_names[e], cur.digest, ref_digest);
                }
                if (!best[e].valid || cur.elapsed_ns < best[e].elapsed_ns) {
                    best[e] = cur;
                }
            }
        }

        for (int e = 0; e < 3; e++) {
            char *rargv[] = {"taskset", "-c", core_mask, (char *)bins[e], rbuf, k.name, NULL};
            char out[4096], err[4096];
            long rss = 0;
            if (run_capture(rargv, out, sizeof(out), err, sizeof(err), &rss) == 0) {
                best[e].max_rss_kb = rss;
            }
            if (do_futex) {
                char *fargv[] = {"taskset", "-c", core_mask, "strace", "-f", "-c", "-e", "futex", (char *)bins[e], rbuf, k.name, NULL};
                char fout[4096], ferr[8192];
                if (run_capture(fargv, fout, sizeof(fout), ferr, sizeof(ferr), NULL) == 0) {
                    best[e].futex_calls = parse_strace_futex(ferr);
                }
            }
            results[i].eng[e] = best[e];

            double ns_op = (double)best[e].elapsed_ns / (double)(best[e].ops ? best[e].ops : 1);
            if (best[e].has_lat) {
                fprintf(raw_f, "%s\t%d\t%d\t%s\t%llu\t%.1f\t%llu\t%llu\t%llu\t%llu\t%llu\t%llu\t%ld\t%llu\t%llu\t%llu\t%llu\n",
                        k.name, k.cores, k.held_out, eng_names[e],
                        best[e].elapsed_ns, ns_op,
                        best[e].cycles_u, best[e].cycles_k, best[e].cycles_total,
                        best[e].instructions_u, best[e].ctx_switches, best[e].futex_calls,
                        best[e].max_rss_kb, best[e].p50_ns, best[e].p99_ns, best[e].p999_ns,
                        best[e].digest);
            } else {
                fprintf(raw_f, "%s\t%d\t%d\t%s\t%llu\t%.1f\t%llu\t%llu\t%llu\t%llu\t%llu\t%llu\t%ld\t-\t-\t-\t%llu\n",
                        k.name, k.cores, k.held_out, eng_names[e],
                        best[e].elapsed_ns, ns_op,
                        best[e].cycles_u, best[e].cycles_k, best[e].cycles_total,
                        best[e].instructions_u, best[e].ctx_switches, best[e].futex_calls,
                        best[e].max_rss_kb, best[e].digest);
            }
        }
        fflush(raw_f);

        unsigned long long faster_t = best[1].elapsed_ns < best[2].elapsed_ns ? best[1].elapsed_ns : best[2].elapsed_ns;
        unsigned long long faster_c = best[1].cycles_total < best[2].cycles_total ? best[1].cycles_total : best[2].cycles_total;
        results[i].time_ratio = (double)best[0].elapsed_ns / (double)(faster_t ? faster_t : 1);
        results[i].cyc_ratio = (double)best[0].cycles_total / (double)(faster_c ? faster_c : 1);
    }
    fclose(raw_f);

    qsort(results, (size_t)n_kernels, sizeof(RowResult), cmp_row_desc);

    FILE *gaps_f = fopen(gaps_path, "w");
    if (!gaps_f) { perror("gaps.tsv"); return 1; }
    fprintf(gaps_f, "row\tcores\tours\tTokio\tGo\ttime\ttotal cycles\tnote\n");

    double open_t_ln = 0.0, open_c_ln = 0.0;
    int open_n = 0;
    double ho_t_ln = 0.0, ho_c_ln = 0.0;
    int ho_n = 0;

    for (int i = 0; i < n_kernels; i++) {
        RowResult *r = &results[i];
        if (r->digest_ok) {
            if (r->k.held_out) {
                ho_t_ln += log(r->time_ratio);
                if (r->cyc_ratio > 0) ho_c_ln += log(r->cyc_ratio);
                ho_n++;
                continue;
            }
            open_t_ln += log(r->time_ratio);
            if (r->cyc_ratio > 0) open_c_ln += log(r->cyc_ratio);
            open_n++;
        } else if (r->k.held_out) {
            continue;
        }
        double ours_ms = (double)r->eng[0].elapsed_ns / 1e6;
        double tok_ms = (double)r->eng[1].elapsed_ns / 1e6;
        double go_ms = (double)r->eng[2].elapsed_ns / 1e6;
        const char *peer = r->eng[1].elapsed_ns <= r->eng[2].elapsed_ns ? "Tokio" : "Go";
        double kern_pct = r->eng[0].cycles_total ? (100.0 * (double)r->eng[0].cycles_k / (double)r->eng[0].cycles_total) : 0.0;
        char note[256];
        if (r->eng[0].has_lat) {
            snprintf(note, sizeof(note), "vs %s; kern=%.0f%%; futex=%llu/%llu/%llu; rss=%ld/%ld/%ldKB; p99=%llu/%llu/%lluns",
                     peer, kern_pct,
                     r->eng[0].futex_calls, r->eng[1].futex_calls, r->eng[2].futex_calls,
                     r->eng[0].max_rss_kb, r->eng[1].max_rss_kb, r->eng[2].max_rss_kb,
                     r->eng[0].p99_ns, r->eng[1].p99_ns, r->eng[2].p99_ns);
        } else {
            snprintf(note, sizeof(note), "vs %s; kern=%.0f%%; futex=%llu/%llu/%llu; rss=%ld/%ld/%ldKB",
                     peer, kern_pct,
                     r->eng[0].futex_calls, r->eng[1].futex_calls, r->eng[2].futex_calls,
                     r->eng[0].max_rss_kb, r->eng[1].max_rss_kb, r->eng[2].max_rss_kb);
        }
        fprintf(gaps_f, "%s\t%d\t%.2fms\t%.2fms\t%.2fms\t%.2fx\t%.2fx\t%s\n",
                r->k.name, r->k.cores, ours_ms, tok_ms, go_ms,
                r->time_ratio, r->cyc_ratio, note);
    }
    if (open_n > 0) {
        fprintf(gaps_f, "# open-geomean (%d)\t-\t-\t-\t-\t%.2fx\t%.2fx\tgeometric mean vs faster of Tokio/Go\n",
                open_n, exp(open_t_ln / open_n), exp(open_c_ln / open_n));
    }
    if (ho_n > 0) {
        fprintf(gaps_f, "# held-out-geomean (%d)\t-\t-\t-\t-\t%.2fx\t%.2fx\theld-out names omitted\n",
                ho_n, exp(ho_t_ln / ho_n), exp(ho_c_ln / ho_n));
    }
    fclose(gaps_f);

    printf("Wrote %s and %s (open=%d held-out=%d digests_ok=%d)\n",
           raw_path, gaps_path, open_n, ho_n, all_digests_ok);
    return all_digests_ok ? 0 : 1;
}
