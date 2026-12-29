#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <spawn.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

extern char **environ;

typedef struct {
    uint32_t h[8];
    uint8_t buf[64];
    size_t buf_len;
    uint64_t total_len;
} Sha256;

static const uint32_t SHA_K[64] = {
    0x428a2f98u, 0x71374491u, 0xb5c0fbcfu, 0xe9b5dba5u, 0x3956c25bu, 0x59f111f1u, 0x923f82a4u, 0xab1c5ed5u,
    0xd807aa98u, 0x12835b01u, 0x243185beu, 0x550c7dc3u, 0x72be5d74u, 0x80deb1feu, 0x9bdc06a7u, 0xc19bf174u,
    0xe49b69c1u, 0xefbe4786u, 0x0fc19dc6u, 0x240ca1ccu, 0x2de92c6fu, 0x4a7484aau, 0x5cb0a9dcu, 0x76f988dau,
    0x983e5152u, 0xa831c66du, 0xb00327c8u, 0xbf597fc7u, 0xc6e00bf3u, 0xd5a79147u, 0x06ca6351u, 0x14292967u,
    0x27b70a85u, 0x2e1b2138u, 0x4d2c6dfcu, 0x53380d13u, 0x650a7354u, 0x766a0abbu, 0x81c2c92eu, 0x92722c85u,
    0xa2bfe8a1u, 0xa81a664bu, 0xc24b8b70u, 0xc76c51a3u, 0xd192e819u, 0xd6990624u, 0xf40e3585u, 0x106aa070u,
    0x19a4c116u, 0x1e376c08u, 0x2748774cu, 0x34b0bcb5u, 0x391c0cb3u, 0x4ed8aa4au, 0x5b9cca4fu, 0x682e6ff3u,
    0x748f82eeu, 0x78a5636fu, 0x84c87814u, 0x8cc70208u, 0x90befffau, 0xa4506cebu, 0xbef9a3f7u, 0xc67178f2u,
};

static inline uint32_t rotr32(uint32_t x, unsigned n) {
    return (x >> n) | (x << (32u - n));
}

static void sha256_init(Sha256 *ctx) {
    ctx->h[0] = 0x6a09e667u;
    ctx->h[1] = 0xbb67ae85u;
    ctx->h[2] = 0x3c6ef372u;
    ctx->h[3] = 0xa54ff53au;
    ctx->h[4] = 0x510e527fu;
    ctx->h[5] = 0x9b05688cu;
    ctx->h[6] = 0x1f83d9abu;
    ctx->h[7] = 0x5be0cd19u;
    ctx->buf_len = 0;
    ctx->total_len = 0;
}

static void sha256_block(Sha256 *ctx, const uint8_t blk[64]) {
    uint32_t w[64];
    for (int i = 0; i < 16; i++) {
        w[i] = ((uint32_t)blk[4 * i] << 24) |
               ((uint32_t)blk[4 * i + 1] << 16) |
               ((uint32_t)blk[4 * i + 2] << 8) |
               ((uint32_t)blk[4 * i + 3]);
    }
    for (int i = 16; i < 64; i++) {
        uint32_t s0 = rotr32(w[i - 15], 7) ^ rotr32(w[i - 15], 18) ^ (w[i - 15] >> 3);
        uint32_t s1 = rotr32(w[i - 2], 17) ^ rotr32(w[i - 2], 19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16] + s0 + w[i - 7] + s1;
    }
    uint32_t a = ctx->h[0], b = ctx->h[1], c = ctx->h[2], d = ctx->h[3];
    uint32_t e = ctx->h[4], f = ctx->h[5], g = ctx->h[6], h = ctx->h[7];
    for (int i = 0; i < 64; i++) {
        uint32_t s1 = rotr32(e, 6) ^ rotr32(e, 11) ^ rotr32(e, 25);
        uint32_t ch = (e & f) ^ ((~e) & g);
        uint32_t t1 = h + s1 + ch + SHA_K[i] + w[i];
        uint32_t s0 = rotr32(a, 2) ^ rotr32(a, 13) ^ rotr32(a, 22);
        uint32_t maj = (a & b) ^ (a & c) ^ (b & c);
        uint32_t t2 = s0 + maj;
        h = g;
        g = f;
        f = e;
        e = d + t1;
        d = c;
        c = b;
        b = a;
        a = t1 + t2;
    }
    ctx->h[0] += a;
    ctx->h[1] += b;
    ctx->h[2] += c;
    ctx->h[3] += d;
    ctx->h[4] += e;
    ctx->h[5] += f;
    ctx->h[6] += g;
    ctx->h[7] += h;
}

static void sha256_update(Sha256 *ctx, const void *data, size_t len) {
    const uint8_t *p = (const uint8_t *)data;
    ctx->total_len += len;
    if (ctx->buf_len > 0) {
        size_t take = 64 - ctx->buf_len;
        if (take > len) {
            take = len;
        }
        memcpy(ctx->buf + ctx->buf_len, p, take);
        ctx->buf_len += take;
        p += take;
        len -= take;
        if (ctx->buf_len == 64) {
            sha256_block(ctx, ctx->buf);
            ctx->buf_len = 0;
        }
    }
    while (len >= 64) {
        sha256_block(ctx, p);
        p += 64;
        len -= 64;
    }
    if (len > 0) {
        memcpy(ctx->buf, p, len);
        ctx->buf_len = len;
    }
}

static void sha256_final_hex(Sha256 *ctx, char out_hex[65]) {
    uint64_t bit_len = ctx->total_len * 8u;
    uint8_t pad = 0x80u;
    sha256_update(ctx, &pad, 1);
    uint8_t zero = 0;
    while (ctx->buf_len != 56) {
        sha256_update(ctx, &zero, 1);
    }
    uint8_t len_be[8];
    for (int i = 0; i < 8; i++) {
        len_be[i] = (uint8_t)(bit_len >> (56 - 8 * i));
    }
    sha256_update(ctx, len_be, 8);
    static const char HEX[] = "0123456789abcdef";
    for (int i = 0; i < 8; i++) {
        for (int j = 0; j < 8; j++) {
            out_hex[i * 8 + j] = HEX[(ctx->h[i] >> (28 - 4 * j)) & 0xfu];
        }
    }
    out_hex[64] = '\0';
}

static uint64_t splitmix64(uint64_t *state) {
    uint64_t z = (*state += 0x9e3779b97f4a7c15ull);
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ull;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebull;
    return z ^ (z >> 31);
}

static uint64_t mono_ns(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) {
        perror("clock_gettime");
        exit(1);
    }
    return (uint64_t)ts.tv_sec * 1000000000ull + (uint64_t)ts.tv_nsec;
}

typedef struct {
    const char *name;
    const char *filename;
    size_t size;
    uint64_t seed;
} CorpusSpec;

static const CorpusSpec CORPUS[] = {
    {"empty", "empty.txt", 0, 0x4857433434000001ull},
    {"64b", "small_64.txt", 64, 0x4857433434000002ull},
    {"4k", "page_4096.txt", 4096, 0x4857433434000003ull},
    {"stream-1m", "stream_1m.txt", 1048576, 0x4857433434000004ull},
};
#define NUM_CORPUS (sizeof(CORPUS) / sizeof(CORPUS[0]))

typedef struct {
    const char *case_id;
    size_t corpus_idx;
    const char *flag;
    char mode;
} CaseSpec;

static const CaseSpec CASES[] = {
    {"empty-l", 0, "-l", 'l'},
    {"empty-w", 0, "-w", 'w'},
    {"empty-c", 0, "-c", 'c'},
    {"64b-l", 1, "-l", 'l'},
    {"64b-w", 1, "-w", 'w'},
    {"64b-c", 1, "-c", 'c'},
    {"4k-l", 2, "-l", 'l'},
    {"4k-w", 2, "-w", 'w'},
    {"4k-c", 2, "-c", 'c'},
    {"stream-1m-l", 3, "-l", 'l'},
    {"stream-1m-w", 3, "-w", 'w'},
    {"stream-1m-c", 3, "-c", 'c'},
};
#define NUM_CASES (sizeof(CASES) / sizeof(CASES[0]))

static const CaseSpec *find_case(const char *id) {
    for (size_t i = 0; i < NUM_CASES; i++) {
        if (strcmp(CASES[i].case_id, id) == 0) {
            return &CASES[i];
        }
    }
    fprintf(stderr, "unknown case: %s\n", id);
    exit(2);
}

static int is_ascii_ws(uint8_t b) {
    return b == ' ' || (b >= 9 && b <= 13);
}

typedef struct {
    uint64_t lines;
    uint64_t words;
    uint64_t bytes;
} OracleCounts;

static OracleCounts oracle_count(const uint8_t *buf, size_t len) {
    OracleCounts c = {0, 0, (uint64_t)len};
    int in_word = 0;
    for (size_t i = 0; i < len; i++) {
        uint8_t b = buf[i];
        if (b == '\n') {
            c.lines++;
        }
        int ws = is_ascii_ws(b);
        if (!ws && !in_word) {
            c.words++;
        }
        in_word = !ws;
    }
    return c;
}

static uint64_t oracle_select(OracleCounts c, char mode) {
    if (mode == 'l') {
        return c.lines;
    }
    if (mode == 'w') {
        return c.words;
    }
    return c.bytes;
}

static uint8_t *make_corpus_bytes(const CorpusSpec *spec) {
    if (spec->size == 0) {
        return NULL;
    }
    static const char *WORDS[] = {
        "alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel",
        "india", "juliet", "kilo", "lima", "mike", "november", "oscar", "papa",
        "quebec", "romeo", "sierra", "tango", "uniform", "victor", "whiskey", "xray",
        "yankee", "zulu", "pipe", "stdin", "count", "line", "word", "byte",
    };
    const size_t nwords = sizeof(WORDS) / sizeof(WORDS[0]);

    uint8_t *buf = (uint8_t *)malloc(spec->size);
    if (!buf) {
        perror("malloc");
        exit(1);
    }

    uint64_t st = spec->seed;
    size_t pos = 0;

    static const char PREFIX[] = "first\tword two\nthree  four\t";
    size_t pfx_len = strlen(PREFIX);
    if (pfx_len + 4 <= spec->size) {
        memcpy(buf, PREFIX, pfx_len);
        pos = pfx_len;
    }

    size_t reserve = 4;
    while (pos + reserve < spec->size) {
        const char *w = WORDS[splitmix64(&st) % nwords];
        size_t wl = strlen(w);
        size_t avail = spec->size - reserve - pos;
        if (wl > avail) {
            wl = avail;
        }
        memcpy(buf + pos, w, wl);
        pos += wl;
        if (pos + reserve >= spec->size) {
            break;
        }
        uint64_t r = splitmix64(&st) % 100;
        if (r < 55) {
            buf[pos++] = ' ';
        } else if (r < 72) {
            buf[pos++] = '\t';
        } else if (r < 90) {
            buf[pos++] = '\n';
        } else if (r < 95 && pos + 2 + reserve <= spec->size) {
            buf[pos++] = ' ';
            buf[pos++] = ' ';
        } else if (pos + 2 + reserve <= spec->size) {
            buf[pos++] = '\t';
            buf[pos++] = '\n';
        } else {
            buf[pos++] = ' ';
        }
    }

    if (pos < spec->size) {
        size_t rem = spec->size - pos;
        if (rem >= 2 && !is_ascii_ws(buf[pos - 1])) {
            buf[pos++] = ' ';
            rem--;
        }
        static const char TAIL[] = "tail";
        for (size_t i = 0; i < rem; i++) {
            buf[pos++] = (uint8_t)TAIL[i % 4];
        }
    }

    int has_sp = 0, has_tab = 0, has_lf = 0;
    for (size_t i = 0; i < spec->size; i++) {
        if (buf[i] == ' ') {
            has_sp = 1;
        } else if (buf[i] == '\t') {
            has_tab = 1;
        } else if (buf[i] == '\n') {
            has_lf = 1;
        }
        if (buf[i] >= 128 || buf[i] == 0) {
            fprintf(stderr, "non-ASCII byte generated in %s\n", spec->filename);
            exit(1);
        }
    }
    if (!has_sp || !has_tab || !has_lf || is_ascii_ws(buf[spec->size - 1])) {
        fprintf(stderr, "corpus invariant failed for %s\n", spec->filename);
        exit(1);
    }
    return buf;
}

static int cmd_generate(const char *dir) {
    char path[4096];
    for (size_t i = 0; i < NUM_CORPUS; i++) {
        const CorpusSpec *spec = &CORPUS[i];
        uint8_t *buf = make_corpus_bytes(spec);
        int n = snprintf(path, sizeof(path), "%s/%s", dir, spec->filename);
        if (n < 0 || (size_t)n >= sizeof(path)) {
            fprintf(stderr, "path too long\n");
            return 1;
        }
        FILE *fp = fopen(path, "wb");
        if (!fp) {
            perror(path);
            free(buf);
            return 1;
        }
        if (spec->size > 0 && fwrite(buf, 1, spec->size, fp) != spec->size) {
            perror("fwrite");
            fclose(fp);
            free(buf);
            return 1;
        }
        if (fclose(fp) != 0) {
            perror("fclose");
            free(buf);
            return 1;
        }
        free(buf);
    }
    return 0;
}

static uint8_t *load_file(const char *dir, const char *filename, size_t *out_len, char sha_hex[65]) {
    char path[4096];
    int n = snprintf(path, sizeof(path), "%s/%s", dir, filename);
    if (n < 0 || (size_t)n >= sizeof(path)) {
        fprintf(stderr, "path too long\n");
        exit(1);
    }
    FILE *fp = fopen(path, "rb");
    if (!fp) {
        fprintf(stderr, "cannot open %s: %s\n", path, strerror(errno));
        exit(1);
    }
    if (fseek(fp, 0, SEEK_END) != 0) {
        perror("fseek");
        exit(1);
    }
    long sz = ftell(fp);
    if (sz < 0) {
        perror("ftell");
        exit(1);
    }
    rewind(fp);
    uint8_t *buf = NULL;
    if (sz > 0) {
        buf = (uint8_t *)malloc((size_t)sz);
        if (!buf) {
            perror("malloc");
            exit(1);
        }
        if (fread(buf, 1, (size_t)sz, fp) != (size_t)sz) {
            fprintf(stderr, "short read on %s\n", path);
            exit(1);
        }
    }
    fclose(fp);
    *out_len = (size_t)sz;
    if (sha_hex) {
        Sha256 s;
        sha256_init(&s);
        if (sz > 0) {
            sha256_update(&s, buf, (size_t)sz);
        }
        sha256_final_hex(&s, sha_hex);
    }
    return buf;
}

typedef struct {
    int exit_code;
    char out[128];
    size_t out_len;
    char err[256];
    size_t err_len;
    uint64_t cold_start_ns;
    uint64_t elapsed_ns;
    uint64_t peak_rss_bytes;
} LaunchResult;

static LaunchResult run_one(const char *binary, const char *flag, const uint8_t *input, size_t input_len) {
    int in_pipe[2], out_pipe[2], err_pipe[2];
    if (pipe2(in_pipe, O_CLOEXEC) != 0 ||
        pipe2(out_pipe, O_CLOEXEC) != 0 ||
        pipe2(err_pipe, O_CLOEXEC) != 0) {
        perror("pipe2");
        exit(1);
    }

    size_t written = 0;
    int prefilled_closed = 1;
    if (input_len > 0) {
        int cur_sz = fcntl(in_pipe[1], F_GETPIPE_SZ);
        if (cur_sz < 0) {
            cur_sz = 65536;
        }
        if (input_len > (size_t)cur_sz) {
            int set_rc = fcntl(in_pipe[1], F_SETPIPE_SZ, (int)input_len);
            if (set_rc >= 0) {
                cur_sz = set_rc;
            }
        }
        if (input_len <= (size_t)cur_sz) {
            while (written < input_len) {
                ssize_t w = write(in_pipe[1], input + written, input_len - written);
                if (w < 0) {
                    if (errno == EINTR) {
                        continue;
                    }
                    perror("write in_pipe");
                    exit(1);
                }
                written += (size_t)w;
            }
            close(in_pipe[1]);
            in_pipe[1] = -1;
        } else {
            int fl = fcntl(in_pipe[1], F_GETFL, 0);
            fcntl(in_pipe[1], F_SETFL, fl | O_NONBLOCK);
            while (written < input_len) {
                ssize_t w = write(in_pipe[1], input + written, input_len - written);
                if (w > 0) {
                    written += (size_t)w;
                } else if (w < 0 && errno == EINTR) {
                    continue;
                } else {
                    break;
                }
            }
            if (written == input_len) {
                close(in_pipe[1]);
                in_pipe[1] = -1;
            } else {
                prefilled_closed = 0;
            }
        }
    } else {
        close(in_pipe[1]);
        in_pipe[1] = -1;
    }

    posix_spawn_file_actions_t actions;
    posix_spawn_file_actions_init(&actions);
    posix_spawn_file_actions_adddup2(&actions, in_pipe[0], STDIN_FILENO);
    posix_spawn_file_actions_adddup2(&actions, out_pipe[1], STDOUT_FILENO);
    posix_spawn_file_actions_adddup2(&actions, err_pipe[1], STDERR_FILENO);

    char *child_argv[3];
    child_argv[0] = (char *)binary;
    child_argv[1] = (char *)flag;
    child_argv[2] = NULL;

    LaunchResult res;
    memset(&res, 0, sizeof(res));

    uint64_t t0 = mono_ns();
    pid_t pid = 0;
    int rc = posix_spawn(&pid, binary, &actions, NULL, child_argv, environ);
    if (rc != 0) {
        fprintf(stderr, "posix_spawn(%s) failed: %s\n", binary, strerror(rc));
        exit(1);
    }

    close(in_pipe[0]);
    close(out_pipe[1]);
    close(err_pipe[1]);

    uint64_t t_first = 0;
    int got_first = 0;

    if (prefilled_closed) {
        for (;;) {
            char tmp[256];
            ssize_t n = read(out_pipe[0], tmp, sizeof(tmp));
            if (n > 0) {
                if (!got_first) {
                    t_first = mono_ns();
                    got_first = 1;
                }
                size_t space = (res.out_len < sizeof(res.out) - 1) ? (sizeof(res.out) - 1 - res.out_len) : 0;
                size_t copy = ((size_t)n < space) ? (size_t)n : space;
                if (copy > 0) {
                    memcpy(res.out + res.out_len, tmp, copy);
                    res.out_len += copy;
                }
            } else if (n == 0) {
                break;
            } else if (errno != EINTR) {
                perror("read stdout");
                exit(1);
            }
        }
        close(out_pipe[0]);

        for (;;) {
            char tmp[256];
            ssize_t n = read(err_pipe[0], tmp, sizeof(tmp));
            if (n > 0) {
                size_t space = (res.err_len < sizeof(res.err) - 1) ? (sizeof(res.err) - 1 - res.err_len) : 0;
                size_t copy = ((size_t)n < space) ? (size_t)n : space;
                if (copy > 0) {
                    memcpy(res.err + res.err_len, tmp, copy);
                    res.err_len += copy;
                }
            } else if (n == 0) {
                break;
            } else if (errno != EINTR) {
                perror("read stderr");
                exit(1);
            }
        }
        close(err_pipe[0]);
    } else {
        struct pollfd pfds[3];
        pfds[0].fd = out_pipe[0];
        pfds[0].events = POLLIN;
        pfds[1].fd = err_pipe[0];
        pfds[1].events = POLLIN;
        pfds[2].fd = in_pipe[1];
        pfds[2].events = POLLOUT;
        int open_fds = 3;

        while (open_fds > 0) {
            int pr = poll(pfds, 3, -1);
            if (pr < 0) {
                if (errno == EINTR) {
                    continue;
                }
                perror("poll");
                exit(1);
            }
            if (pfds[0].fd >= 0 && (pfds[0].revents & (POLLIN | POLLHUP | POLLERR))) {
                char tmp[256];
                ssize_t n = read(pfds[0].fd, tmp, sizeof(tmp));
                if (n > 0) {
                    if (!got_first) {
                        t_first = mono_ns();
                        got_first = 1;
                    }
                    size_t space = (res.out_len < sizeof(res.out) - 1) ? (sizeof(res.out) - 1 - res.out_len) : 0;
                    size_t copy = ((size_t)n < space) ? (size_t)n : space;
                    if (copy > 0) {
                        memcpy(res.out + res.out_len, tmp, copy);
                        res.out_len += copy;
                    }
                } else if (n == 0 || (n < 0 && errno != EINTR)) {
                    close(pfds[0].fd);
                    pfds[0].fd = -1;
                    open_fds--;
                }
            }
            if (pfds[1].fd >= 0 && (pfds[1].revents & (POLLIN | POLLHUP | POLLERR))) {
                char tmp[256];
                ssize_t n = read(pfds[1].fd, tmp, sizeof(tmp));
                if (n > 0) {
                    size_t space = (res.err_len < sizeof(res.err) - 1) ? (sizeof(res.err) - 1 - res.err_len) : 0;
                    size_t copy = ((size_t)n < space) ? (size_t)n : space;
                    if (copy > 0) {
                        memcpy(res.err + res.err_len, tmp, copy);
                        res.err_len += copy;
                    }
                } else if (n == 0 || (n < 0 && errno != EINTR)) {
                    close(pfds[1].fd);
                    pfds[1].fd = -1;
                    open_fds--;
                }
            }
            if (pfds[2].fd >= 0 && (pfds[2].revents & (POLLOUT | POLLERR | POLLHUP))) {
                ssize_t w = write(pfds[2].fd, input + written, input_len - written);
                if (w > 0) {
                    written += (size_t)w;
                    if (written >= input_len) {
                        close(pfds[2].fd);
                        pfds[2].fd = -1;
                        open_fds--;
                    }
                } else if (w < 0 && (errno == EAGAIN || errno == EINTR)) {
                    continue;
                } else {
                    close(pfds[2].fd);
                    pfds[2].fd = -1;
                    open_fds--;
                }
            }
        }
    }

    int status = 0;
    struct rusage ru;
    memset(&ru, 0, sizeof(ru));
    while (wait4(pid, &status, 0, &ru) < 0) {
        if (errno != EINTR) {
            perror("wait4");
            exit(1);
        }
    }
    uint64_t t_exit = mono_ns();
    posix_spawn_file_actions_destroy(&actions);

    res.out[res.out_len] = '\0';
    res.err[res.err_len] = '\0';
    res.exit_code = WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status);
    res.elapsed_ns = t_exit - t0;
    res.cold_start_ns = got_first ? (t_first - t0) : res.elapsed_ns;
    res.peak_rss_bytes = (uint64_t)ru.ru_maxrss * 1024ull;
    return res;
}

static void verify_decimal_newline(const char *label, const LaunchResult *r, const char *expected, size_t expected_len) {
    if (r->exit_code != 0) {
        fprintf(stderr, "%s: non-zero exit %d (stderr: '%s')\n", label, r->exit_code, r->err);
        exit(1);
    }
    if (r->err_len != 0) {
        fprintf(stderr, "%s: unexpected stderr: '%s'\n", label, r->err);
        exit(1);
    }
    if (r->out_len < 2 || r->out[r->out_len - 1] != '\n') {
        fprintf(stderr, "%s: stdout not decimal+LF: '%s'\n", label, r->out);
        exit(1);
    }
    for (size_t i = 0; i + 1 < r->out_len; i++) {
        if (r->out[i] < '0' || r->out[i] > '9') {
            fprintf(stderr, "%s: non-digit in stdout: '%s'\n", label, r->out);
            exit(1);
        }
    }
    if (r->out_len != expected_len || memcmp(r->out, expected, expected_len) != 0) {
        fprintf(stderr, "%s: stdout mismatch: got '%s', expected '%s'\n", label, r->out, expected);
        exit(1);
    }
}

static int cmd_oracle(const char *dir, const char *hwc_bin, const char *wc_bin) {
    uint8_t *bufs[NUM_CORPUS];
    size_t lens[NUM_CORPUS];
    OracleCounts counts[NUM_CORPUS];

    for (size_t i = 0; i < NUM_CORPUS; i++) {
        bufs[i] = load_file(dir, CORPUS[i].filename, &lens[i], NULL);
        if (lens[i] != CORPUS[i].size) {
            fprintf(stderr, "corpus %s size %zu != expected %zu\n", CORPUS[i].filename, lens[i], CORPUS[i].size);
            return 1;
        }
        counts[i] = oracle_count(bufs[i], lens[i]);
    }

    for (size_t i = 0; i < NUM_CASES; i++) {
        const CaseSpec *cs = &CASES[i];
        uint64_t expected_val = oracle_select(counts[cs->corpus_idx], cs->mode);
        char expected[64];
        int en = snprintf(expected, sizeof(expected), "%llu\n", (unsigned long long)expected_val);

        LaunchResult h = run_one(hwc_bin, cs->flag, bufs[cs->corpus_idx], lens[cs->corpus_idx]);
        LaunchResult u = run_one(wc_bin, cs->flag, bufs[cs->corpus_idx], lens[cs->corpus_idx]);

        verify_decimal_newline("hwc", &h, expected, (size_t)en);
        verify_decimal_newline("uutils-wc", &u, expected, (size_t)en);
        if (h.out_len != u.out_len || memcmp(h.out, u.out, h.out_len) != 0) {
            fprintf(stderr, "case %s byte mismatch between hwc and wc\n", cs->case_id);
            return 1;
        }

        Sha256 sha;
        sha256_init(&sha);
        sha256_update(&sha, h.out, h.out_len);
        char hex[65];
        sha256_final_hex(&sha, hex);
        printf("%s %zu %llu %s\n", cs->case_id, lens[cs->corpus_idx], (unsigned long long)expected_val, hex);
    }

    for (size_t i = 0; i < NUM_CORPUS; i++) {
        free(bufs[i]);
    }
    return 0;
}

static void perf_toggle(const char *ctl, const char *ack, const char *cmd) {
    if (!ctl || !ack) {
        return;
    }
    int fd = open(ctl, O_WRONLY);
    if (fd < 0) {
        perror("open perf.ctl");
        exit(1);
    }
    size_t len = strlen(cmd);
    if (write(fd, cmd, len) != (ssize_t)len) {
        perror("write perf.ctl");
        exit(1);
    }
    close(fd);
    int afd = open(ack, O_RDONLY);
    if (afd < 0) {
        perror("open perf.ack");
        exit(1);
    }
    char buf[5];
    size_t got = 0;
    while (got < sizeof(buf)) {
        ssize_t n = read(afd, buf + got, sizeof(buf) - got);
        if (n <= 0) {
            fprintf(stderr, "perf.ack short read\n");
            exit(1);
        }
        got += (size_t)n;
    }
    close(afd);
    if (memcmp(buf, "ack\n\0", 5) != 0) {
        fprintf(stderr, "perf.ack bad reply\n");
        exit(1);
    }
}

static int cmp_u64(const void *a, const void *b) {
    uint64_t x = *(const uint64_t *)a;
    uint64_t y = *(const uint64_t *)b;
    return (x > y) - (x < y);
}

static uint64_t percentile_ns(const uint64_t *sorted, uint64_t n, uint64_t pct) {
    uint64_t idx = (n * pct) / 100;
    if (idx >= n) {
        idx = n - 1;
    }
    return sorted[idx];
}

static int cmd_bench(const char *dir, const char *binary, const char *case_id,
                     uint64_t launches, const char *ctl, const char *ack) {
    const CaseSpec *cs = find_case(case_id);
    const CorpusSpec *spec = &CORPUS[cs->corpus_idx];
    size_t input_len = 0;
    char input_sha[65];
    uint8_t *input = load_file(dir, spec->filename, &input_len, input_sha);
    OracleCounts oc = oracle_count(input, input_len);
    uint64_t expected_val = oracle_select(oc, cs->mode);
    char expected[64];
    int en = snprintf(expected, sizeof(expected), "%llu\n", (unsigned long long)expected_val);

    LaunchResult warm = run_one(binary, cs->flag, input, input_len);
    verify_decimal_newline("warmup", &warm, expected, (size_t)en);

    uint64_t *cold_arr = (uint64_t *)malloc(launches * sizeof(uint64_t));
    uint64_t *elap_arr = (uint64_t *)malloc(launches * sizeof(uint64_t));
    if (!cold_arr || !elap_arr) {
        perror("malloc");
        exit(1);
    }

    int use_fifo = 0;
    if (ctl && ack) {
        struct stat st1, st2;
        if (stat(ctl, &st1) == 0 && stat(ack, &st2) == 0) {
            use_fifo = 1;
        }
    }

    uint64_t total_cold = 0;
    uint64_t total_elap = 0;
    uint64_t peak_rss = 0;

    if (use_fifo) {
        perf_toggle(ctl, ack, "enable\n");
    }
    for (uint64_t i = 0; i < launches; i++) {
        LaunchResult r = run_one(binary, cs->flag, input, input_len);
        verify_decimal_newline(case_id, &r, expected, (size_t)en);
        cold_arr[i] = r.cold_start_ns;
        elap_arr[i] = r.elapsed_ns;
        total_cold += r.cold_start_ns;
        total_elap += r.elapsed_ns;
        if (r.peak_rss_bytes > peak_rss) {
            peak_rss = r.peak_rss_bytes;
        }
    }
    if (use_fifo) {
        perf_toggle(ctl, ack, "disable\n");
    }

    qsort(cold_arr, (size_t)launches, sizeof(uint64_t), cmp_u64);
    qsort(elap_arr, (size_t)launches, sizeof(uint64_t), cmp_u64);

    Sha256 osha;
    sha256_init(&osha);
    sha256_update(&osha, expected, (size_t)en);
    char out_sha[65];
    sha256_final_hex(&osha, out_sha);

    printf("{\"case\":\"%s\",\"flag\":\"%s\",\"input_bytes\":%zu,\"input_sha256\":\"%s\","
           "\"units\":%llu,\"count\":%llu,\"out_sha256\":\"%s\","
           "\"cold_start_median_ns\":%llu,\"cold_start_p95_ns\":%llu,\"total_cold_start_ns\":%llu,"
           "\"elapsed_median_ns\":%llu,\"elapsed_p95_ns\":%llu,\"total_elapsed_ns\":%llu,"
           "\"peak_rss_bytes\":%llu}\n",
           cs->case_id, cs->flag, input_len, input_sha,
           (unsigned long long)launches, (unsigned long long)expected_val, out_sha,
           (unsigned long long)cold_arr[launches / 2],
           (unsigned long long)percentile_ns(cold_arr, launches, 95),
           (unsigned long long)total_cold,
           (unsigned long long)elap_arr[launches / 2],
           (unsigned long long)percentile_ns(elap_arr, launches, 95),
           (unsigned long long)total_elap,
           (unsigned long long)peak_rss);

    free(cold_arr);
    free(elap_arr);
    free(input);
    return 0;
}

static int cmd_ab(const char *dir, const char *hwc_bin, const char *wc_bin,
                  const char *case_id, uint64_t launches) {
    const CaseSpec *cs = find_case(case_id);
    const CorpusSpec *spec = &CORPUS[cs->corpus_idx];
    size_t input_len = 0;
    char input_sha[65];
    uint8_t *input = load_file(dir, spec->filename, &input_len, input_sha);
    OracleCounts oc = oracle_count(input, input_len);
    uint64_t expected_val = oracle_select(oc, cs->mode);
    char expected[64];
    int en = snprintf(expected, sizeof(expected), "%llu\n", (unsigned long long)expected_val);

    LaunchResult w0 = run_one(hwc_bin, cs->flag, input, input_len);
    LaunchResult w1 = run_one(wc_bin, cs->flag, input, input_len);
    verify_decimal_newline("warmup-hwc", &w0, expected, (size_t)en);
    verify_decimal_newline("warmup-wc", &w1, expected, (size_t)en);

    uint64_t *h_cold = (uint64_t *)malloc(launches * sizeof(uint64_t));
    uint64_t *h_elap = (uint64_t *)malloc(launches * sizeof(uint64_t));
    uint64_t *u_cold = (uint64_t *)malloc(launches * sizeof(uint64_t));
    uint64_t *u_elap = (uint64_t *)malloc(launches * sizeof(uint64_t));
    if (!h_cold || !h_elap || !u_cold || !u_elap) {
        perror("malloc");
        exit(1);
    }

    uint64_t h_rss = 0, u_rss = 0;
    for (uint64_t i = 0; i < launches; i++) {
        if ((i & 1u) == 0u) {
            LaunchResult rh = run_one(hwc_bin, cs->flag, input, input_len);
            LaunchResult ru = run_one(wc_bin, cs->flag, input, input_len);
            verify_decimal_newline("hwc", &rh, expected, (size_t)en);
            verify_decimal_newline("uutils-wc", &ru, expected, (size_t)en);
            h_cold[i] = rh.cold_start_ns;
            h_elap[i] = rh.elapsed_ns;
            u_cold[i] = ru.cold_start_ns;
            u_elap[i] = ru.elapsed_ns;
            if (rh.peak_rss_bytes > h_rss) h_rss = rh.peak_rss_bytes;
            if (ru.peak_rss_bytes > u_rss) u_rss = ru.peak_rss_bytes;
        } else {
            LaunchResult ru = run_one(wc_bin, cs->flag, input, input_len);
            LaunchResult rh = run_one(hwc_bin, cs->flag, input, input_len);
            verify_decimal_newline("uutils-wc", &ru, expected, (size_t)en);
            verify_decimal_newline("hwc", &rh, expected, (size_t)en);
            h_cold[i] = rh.cold_start_ns;
            h_elap[i] = rh.elapsed_ns;
            u_cold[i] = ru.cold_start_ns;
            u_elap[i] = ru.elapsed_ns;
            if (rh.peak_rss_bytes > h_rss) h_rss = rh.peak_rss_bytes;
            if (ru.peak_rss_bytes > u_rss) u_rss = ru.peak_rss_bytes;
        }
    }

    qsort(h_cold, (size_t)launches, sizeof(uint64_t), cmp_u64);
    qsort(h_elap, (size_t)launches, sizeof(uint64_t), cmp_u64);
    qsort(u_cold, (size_t)launches, sizeof(uint64_t), cmp_u64);
    qsort(u_elap, (size_t)launches, sizeof(uint64_t), cmp_u64);

    uint64_t hc_med = h_cold[launches / 2], hc_p95 = percentile_ns(h_cold, launches, 95);
    uint64_t he_med = h_elap[launches / 2], he_p95 = percentile_ns(h_elap, launches, 95);
    uint64_t uc_med = u_cold[launches / 2], uc_p95 = percentile_ns(u_cold, launches, 95);
    uint64_t ue_med = u_elap[launches / 2], ue_p95 = percentile_ns(u_elap, launches, 95);

    printf("{\"case\":\"%s\",\"input_bytes\":%zu,\"launches\":%llu,\"count\":%llu,"
           "\"hwc\":{\"cold_start_median_ns\":%llu,\"cold_start_p95_ns\":%llu,"
           "\"elapsed_median_ns\":%llu,\"elapsed_p95_ns\":%llu,\"peak_rss_bytes\":%llu},"
           "\"uutils_wc\":{\"cold_start_median_ns\":%llu,\"cold_start_p95_ns\":%llu,"
           "\"elapsed_median_ns\":%llu,\"elapsed_p95_ns\":%llu,\"peak_rss_bytes\":%llu},"
           "\"ratio\":{\"cold_start_median\":%.3f,\"elapsed_median\":%.3f}}\n",
           cs->case_id, input_len, (unsigned long long)launches, (unsigned long long)expected_val,
           (unsigned long long)hc_med, (unsigned long long)hc_p95,
           (unsigned long long)he_med, (unsigned long long)he_p95, (unsigned long long)h_rss,
           (unsigned long long)uc_med, (unsigned long long)uc_p95,
           (unsigned long long)ue_med, (unsigned long long)ue_p95, (unsigned long long)u_rss,
           (double)hc_med / (double)uc_med,
           (double)he_med / (double)ue_med);

    free(h_cold);
    free(h_elap);
    free(u_cold);
    free(u_elap);
    free(input);
    return 0;
}

int main(int argc, char **argv) {
    setenv("LC_ALL", "C", 1);
    if (argc == 3 && strcmp(argv[1], "generate") == 0) {
        return cmd_generate(argv[2]);
    }
    if (argc == 5 && strcmp(argv[1], "oracle") == 0) {
        return cmd_oracle(argv[2], argv[3], argv[4]);
    }
    if (argc >= 6 && strcmp(argv[1], "bench") == 0) {
        uint64_t launches = strtoull(argv[5], NULL, 10);
        if (launches == 0) {
            fprintf(stderr, "launches must be > 0\n");
            return 2;
        }
        const char *ctl = NULL, *ack = NULL;
        if (argc >= 9 && strcmp(argv[6], "--perf-fifo") == 0) {
            ctl = argv[7];
            ack = argv[8];
        }
        return cmd_bench(argv[2], argv[3], argv[4], launches, ctl, ack);
    }
    if (argc == 7 && strcmp(argv[1], "ab") == 0) {
        uint64_t launches = strtoull(argv[6], NULL, 10);
        if (launches == 0) {
            fprintf(stderr, "launches must be > 0\n");
            return 2;
        }
        return cmd_ab(argv[2], argv[3], argv[4], argv[5], launches);
    }
    fprintf(stderr,
            "usage:\n"
            "  driver generate <dir>\n"
            "  driver oracle <dir> <hwc-bin> <wc-bin>\n"
            "  driver bench <dir> <binary> <case> <launches> [--perf-fifo <ctl> <ack>]\n"
            "  driver ab <dir> <hwc-bin> <wc-bin> <case> <launches>\n");
    return 2;
}
