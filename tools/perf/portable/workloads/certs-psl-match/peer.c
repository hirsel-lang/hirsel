#define _POSIX_C_SOURCE 200809L
#include <libpsl.h>
#include <fcntl.h>
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static void require(int ok, const char *why) {
    if (!ok) {
        fprintf(stderr, "peer: %s\n", why);
        exit(1);
    }
}

static uint64_t now_ns(void) {
    struct timespec t;
    require(!clock_gettime(CLOCK_MONOTONIC, &t), "clock");
    return (uint64_t)t.tv_sec * UINT64_C(1000000000) + (uint64_t)t.tv_nsec;
}

static void toggle(const char *ctl, const char *ack, const char *command) {
    int fd = open(ctl, O_WRONLY);
    require(fd >= 0 && write(fd, command, strlen(command)) == (ssize_t)strlen(command)
            && !close(fd), "perf control");
    fd = open(ack, O_RDONLY);
    char buf[5];
    require(fd >= 0 && read(fd, buf, 5) == 5 && !memcmp(buf, "ack\n", 5)
            && !close(fd), "perf acknowledgement");
}

static char *read_file_all(const char *path, size_t *out_len) {
    FILE *f = fopen(path, "rb");
    require(f != NULL, "open input");
    require(fseek(f, 0, SEEK_END) == 0, "seek end");
    long sz = ftell(f);
    require(sz >= 0, "ftell");
    require(fseek(f, 0, SEEK_SET) == 0, "seek set");
    char *buf = malloc((size_t)sz + 1);
    require(buf != NULL, "oom input");
    if (sz > 0) {
        require(fread(buf, 1, (size_t)sz, f) == (size_t)sz, "fread");
    }
    buf[sz] = '\0';
    fclose(f);
    *out_len = (size_t)sz;
    return buf;
}

typedef struct {
    char **items;
    size_t *lens;
    size_t count;
    char *buf;
} lines_t;

static lines_t load_lines(const char *path) {
    size_t sz = 0;
    char *buf = read_file_all(path, &sz);
    size_t count = 0;
    for (size_t i = 0; i < sz; ++i) {
        if (buf[i] == '\n') count++;
    }
    char **items = malloc(count * sizeof(char *));
    size_t *lens = malloc(count * sizeof(size_t));
    require(items != NULL && lens != NULL, "oom lines");
    size_t idx = 0, start = 0;
    for (size_t i = 0; i < sz; ++i) {
        if (buf[i] == '\n') {
            buf[i] = '\0';
            items[idx] = buf + start;
            lens[idx] = i - start;
            idx++;
            start = i + 1;
        }
    }
    require(idx == count, "line count");
    lines_t out = { items, lens, count, buf };
    return out;
}

static inline uint64_t fold_bytes(uint64_t h, const char *s, size_t n) {
    h = h * UINT64_C(31) + (uint64_t)n;
    for (size_t i = 0; i < n; ++i) {
        h = h * UINT64_C(31) + (uint64_t)(unsigned char)s[i];
    }
    return h;
}

static inline uint64_t fold_str_fixed(uint64_t live, const char *s, size_t n) {
    uint64_t b0 = n > 0 ? (uint64_t)(unsigned char)s[0] : 0;
    uint64_t b1 = n > 0 ? (uint64_t)(unsigned char)s[n - 1] : 0;
    uint64_t v = ((uint64_t)n << 16) ^ b0 ^ (b1 << 8);
    return live * UINT64_C(31) + v;
}

static inline uint64_t fold_off_fixed(uint64_t live, const char *s, size_t slen, const char *reg) {
    if (!reg) {
        return live * UINT64_C(31) + UINT64_C(0xdead);
    }
    uint64_t off = (uint64_t)(reg - s);
    uint64_t rlen = (uint64_t)slen - off;
    uint64_t b0 = (uint64_t)(unsigned char)reg[0];
    uint64_t b1 = (uint64_t)(unsigned char)s[slen - 1];
    uint64_t v = (off << 16) ^ (rlen << 8) ^ b0 ^ (b1 << 24);
    return live * UINT64_C(31) + v;
}

static inline char *ascii_domain_bucket(const psl_ctx_t *psl, const char *name, size_t n, size_t *out_len) {
    size_t start = (n >= 2 && name[0] == '*' && name[1] == '.') ? 2 : 0;
    size_t end = (n > start && name[n - 1] == '.') ? n - 1 : n;
    size_t host_len = end - start;
    const char *host = name + start;
    int has_upper = 0;
    for (size_t i = 0; i < host_len; ++i) {
        unsigned char c = (unsigned char)host[i];
        if (c >= 'A' && c <= 'Z') {
            has_upper = 1;
            break;
        }
    }
    char stack_buf[320];
    char *lower_alloc = NULL;
    const char *work = NULL;
    if (has_upper) {
        char *tmp = (host_len < sizeof(stack_buf)) ? stack_buf : malloc(host_len + 1);
        require(tmp != NULL, "oom lower");
        memcpy(tmp, host, host_len);
        tmp[host_len] = '\0';
        psl_error_t rc = psl_str_to_utf8lower(tmp, "utf-8", NULL, &lower_alloc);
        require(rc == PSL_SUCCESS && lower_alloc != NULL, "utf8lower");
        if (tmp != stack_buf) free(tmp);
        work = lower_alloc;
    } else if (end == n) {
        work = host;
    } else {
        char *tmp = (host_len < sizeof(stack_buf)) ? stack_buf : malloc(host_len + 1);
        require(tmp != NULL, "oom trim");
        memcpy(tmp, host, host_len);
        tmp[host_len] = '\0';
        work = tmp;
    }
    const char *reg = psl_registrable_domain(psl, work);
    const char *chosen = reg ? reg : work;
    size_t clen = strlen(chosen);
    char *out = malloc(7 + clen + 1);
    require(out != NULL, "oom bucket");
    memcpy(out, "domain/", 7);
    memcpy(out + 7, chosen, clen + 1);
    *out_len = 7 + clen;
    if (lower_alloc) psl_free_string(lower_alloc);
    else if (work != host && work != stack_buf) free((void *)work);
    return out;
}

typedef struct {
    const char *row;
    int mode_id;
    const char *file;
    uint64_t rounds;
} row_spec_t;

static const row_spec_t SPECS[] = {
    { "plain",            0, "plain.txt",         4 },
    { "capitals",         1, "capitals.txt",      4 },
    { "deep",             0, "deep.txt",          2 },
    { "wild-excl",        0, "wild-excl.txt",     4 },
    { "idn-utf8",         0, "idn-utf8.txt",      4 },
    { "idn-punycode",     0, "idn-punycode.txt",  4 },
    { "unregistrable",    0, "unregistrable.txt", 8 },
    { "random-cold",      0, "random-cold.txt",   4 },
    { "registered-owned", 2, "plain.txt",         4 },
    { "domain-bucket",    3, "domain-bucket.txt", 4 },
    { "harness-noop",     4, "plain.txt",         8 },
};

static int ends_with(const char *s, const char *suffix) {
    size_t sl = strlen(s), xl = strlen(suffix);
    return sl >= xl && strcmp(s + sl - xl, suffix) == 0;
}

int main(int argc, char **argv) {
    if (argc >= 2 && strcmp(argv[1], "info") == 0) {
        const psl_ctx_t *psl = psl_builtin();
        printf("{\"version\":\"%s\",\"suffixes\":%d,\"exceptions\":%d,\"wildcards\":%d}\n",
               psl_get_version(),
               psl_suffix_count(psl),
               psl_suffix_exception_count(psl),
               psl_suffix_wildcard_count(psl));
        return 0;
    }
    require(argc >= 4, "usage: peer <row> <setup_dir> <work_dir>");
    const char *row = argv[1];
    const char *setup_dir = argv[2];
    const char *work_dir = argv[3];

    const row_spec_t *spec = NULL;
    for (size_t i = 0; i < sizeof(SPECS) / sizeof(SPECS[0]); ++i) {
        if (strcmp(SPECS[i].row, row) == 0) {
            spec = &SPECS[i];
            break;
        }
    }
    require(spec != NULL, "unknown row");

    const psl_ctx_t *psl = psl_builtin();
    require(psl != NULL, "builtin psl");

    char corpus_path[4096];
    int n_cp = snprintf(corpus_path, sizeof(corpus_path), "%s/corpus/%s", setup_dir, spec->file);
    require(n_cp > 0 && (size_t)n_cp < sizeof(corpus_path), "corpus path");

    char ctl_path[4096], ack_path[4096];
    int n_ctl = snprintf(ctl_path, sizeof(ctl_path), "%s/perf.ctl", work_dir);
    int n_ack = snprintf(ack_path, sizeof(ack_path), "%s/perf.ack", work_dir);
    require(n_ctl > 0 && (size_t)n_ctl < sizeof(ctl_path), "ctl path");
    require(n_ack > 0 && (size_t)n_ack < sizeof(ack_path), "ack path");

    lines_t lines = load_lines(corpus_path);
    size_t n = lines.count;
    int has_fifo = (access(ctl_path, F_OK) == 0);
    uint64_t rounds = (strcmp(work_dir, "check") == 0 || ends_with(work_dir, "/check")) ? 1 : spec->rounds;

    uint64_t live = 1;
    if (has_fifo) toggle(ctl_path, ack_path, "enable\n");
    uint64_t t0 = now_ns();
    if (spec->mode_id == 0) {
        for (uint64_t r = 0; r < rounds; ++r) {
            for (size_t i = 0; i < n; ++i) {
                const char *s = lines.items[i];
                const char *reg = psl_registrable_domain(psl, s);
                live = fold_off_fixed(live, s, lines.lens[i], reg);
            }
        }
    } else if (spec->mode_id == 1) {
        for (uint64_t r = 0; r < rounds; ++r) {
            for (size_t i = 0; i < n; ++i) {
                char *lower = NULL;
                psl_error_t rc = psl_str_to_utf8lower(lines.items[i], "utf-8", NULL, &lower);
                require(rc == PSL_SUCCESS && lower != NULL, "utf8lower");
                const char *reg = psl_registrable_domain(psl, lower);
                if (reg) {
                    size_t rlen = strlen(reg);
                    live = fold_str_fixed(live, reg, rlen);
                } else {
                    live = live * UINT64_C(31) + UINT64_C(0xdead);
                }
                psl_free_string(lower);
            }
        }
    } else if (spec->mode_id == 2) {
        for (uint64_t r = 0; r < rounds; ++r) {
            for (size_t i = 0; i < n; ++i) {
                const char *reg = psl_registrable_domain(psl, lines.items[i]);
                if (reg) {
                    size_t rlen = strlen(reg);
                    char *copy = malloc(rlen + 1);
                    require(copy != NULL, "oom owned");
                    memcpy(copy, reg, rlen + 1);
                    live = fold_str_fixed(live, copy, rlen);
                    free(copy);
                } else {
                    live = live * UINT64_C(31) + UINT64_C(0xdead);
                }
            }
        }
    } else if (spec->mode_id == 3) {
        for (uint64_t r = 0; r < rounds; ++r) {
            for (size_t i = 0; i < n; ++i) {
                size_t blen = 0;
                char *bkt = ascii_domain_bucket(psl, lines.items[i], lines.lens[i], &blen);
                live = fold_str_fixed(live, bkt, blen);
                free(bkt);
            }
        }
    } else {
        for (uint64_t r = 0; r < rounds; ++r) {
            for (size_t i = 0; i < n; ++i) {
                live = fold_str_fixed(live, lines.items[i], lines.lens[i]);
            }
        }
    }
    uint64_t elapsed = now_ns() - t0;
    if (has_fifo) toggle(ctl_path, ack_path, "disable\n");

    uint64_t digest = 1;
    uint64_t found = 0;
    if (spec->mode_id == 0) {
        for (size_t i = 0; i < n; ++i) {
            const char *s = lines.items[i];
            const char *reg = psl_registrable_domain(psl, s);
            if (!reg) {
                digest = digest * UINT64_C(31) + UINT64_C(0x10000);
            } else {
                found++;
                size_t slen = lines.lens[i] - (size_t)(reg - s);
                digest = fold_bytes(digest, reg, slen);
            }
        }
    } else if (spec->mode_id == 1) {
        for (size_t i = 0; i < n; ++i) {
            char *lower = NULL;
            psl_error_t rc = psl_str_to_utf8lower(lines.items[i], "utf-8", NULL, &lower);
            require(rc == PSL_SUCCESS && lower != NULL, "utf8lower");
            const char *reg = psl_registrable_domain(psl, lower);
            if (!reg) {
                digest = digest * UINT64_C(31) + UINT64_C(0x10000);
            } else {
                found++;
                size_t rlen = strlen(reg);
                digest = fold_bytes(digest, reg, rlen);
            }
            psl_free_string(lower);
        }
    } else if (spec->mode_id == 2) {
        for (size_t i = 0; i < n; ++i) {
            const char *reg = psl_registrable_domain(psl, lines.items[i]);
            if (!reg) {
                digest = digest * UINT64_C(31) + UINT64_C(0x10000);
            } else {
                found++;
                size_t rlen = strlen(reg);
                digest = fold_bytes(digest, reg, rlen);
            }
        }
    } else if (spec->mode_id == 3) {
        for (size_t i = 0; i < n; ++i) {
            size_t blen = 0;
            char *bkt = ascii_domain_bucket(psl, lines.items[i], lines.lens[i], &blen);
            found++;
            digest = fold_bytes(digest, bkt, blen);
            free(bkt);
        }
    } else {
        for (size_t i = 0; i < n; ++i) {
            found++;
            digest = fold_bytes(digest, lines.items[i], lines.lens[i]);
        }
    }
    free(lines.items);
    free(lines.lens);
    free(lines.buf);

    printf("{\"row\":\"%s\",\"rounds\":%" PRIu64 ",\"names\":%" PRIu64 ",\"found\":%" PRIu64 ",\"live\":\"%" PRIu64 "\",\"digest\":\"%" PRIu64 "\",\"kernel_ns\":%" PRIu64 "}\n",
           row, rounds, rounds * (uint64_t)n, found, live, digest, elapsed);
    return 0;
}
