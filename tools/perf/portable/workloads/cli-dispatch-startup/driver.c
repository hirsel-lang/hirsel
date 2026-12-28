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

typedef enum {
    KIND_VERSION = 0,
    KIND_HELP = 1,
    KIND_DISPATCH = 2,
    KIND_ERROR = 3,
} Kind;

typedef struct {
    Kind kind;
    int expected_exit;
    char **argv;
    size_t argc;
    char **envp;
    size_t envc;
} Vector;

typedef struct {
    Vector *items;
    size_t count;
    char sha256[65];
} Schedule;

static char *xstrdup(const char *s) {
    size_t n = strlen(s);
    char *p = (char *)malloc(n + 1);
    if (!p) {
        perror("malloc");
        exit(1);
    }
    memcpy(p, s, n + 1);
    return p;
}

static uint64_t mono_ns(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) {
        perror("clock_gettime");
        exit(1);
    }
    return (uint64_t)ts.tv_sec * 1000000000ull + (uint64_t)ts.tv_nsec;
}

static Schedule load_schedule(const char *path) {
    FILE *fp = fopen(path, "rb");
    if (!fp) {
        fprintf(stderr, "cannot open schedule %s: %s\n", path, strerror(errno));
        exit(1);
    }
    if (fseek(fp, 0, SEEK_END) != 0) {
        perror("fseek");
        exit(1);
    }
    long fsz = ftell(fp);
    if (fsz < 0) {
        perror("ftell");
        exit(1);
    }
    rewind(fp);
    size_t sz = (size_t)fsz;
    char *buf = (char *)malloc(sz + 1);
    if (!buf) {
        perror("malloc");
        exit(1);
    }
    if (fread(buf, 1, sz, fp) != sz) {
        fprintf(stderr, "short read on %s\n", path);
        exit(1);
    }
    fclose(fp);
    buf[sz] = '\0';

    Schedule sched;
    memset(&sched, 0, sizeof(sched));
    Sha256 sha;
    sha256_init(&sha);
    sha256_update(&sha, buf, sz);
    sha256_final_hex(&sha, sched.sha256);

    size_t cap = 256;
    sched.items = (Vector *)calloc(cap, sizeof(Vector));
    if (!sched.items) {
        perror("calloc");
        exit(1);
    }

    char *p = buf;
    while (*p != '\0') {
        char *nl = strchr(p, '\n');
        if (nl) {
            *nl = '\0';
        }
        if (*p == '\0') {
            if (!nl) {
                break;
            }
            p = nl + 1;
            continue;
        }
        if (sched.count == cap) {
            cap *= 2;
            sched.items = (Vector *)realloc(sched.items, cap * sizeof(Vector));
            if (!sched.items) {
                perror("realloc");
                exit(1);
            }
        }
        Vector *v = &sched.items[sched.count++];
        memset(v, 0, sizeof(*v));

        char *cols[64];
        size_t ncols = 0;
        char *tok = p;
        while (1) {
            if (ncols >= 64) {
                fprintf(stderr, "too many columns in schedule\n");
                exit(1);
            }
            char *tab = strchr(tok, '\t');
            cols[ncols++] = tok;
            if (!tab) {
                break;
            }
            *tab = '\0';
            tok = tab + 1;
        }
        if (ncols < 3) {
            fprintf(stderr, "malformed schedule row\n");
            exit(1);
        }
        if (strcmp(cols[0], "version") == 0) {
            v->kind = KIND_VERSION;
            v->expected_exit = 0;
        } else if (strcmp(cols[0], "help") == 0) {
            v->kind = KIND_HELP;
            v->expected_exit = 0;
        } else if (strcmp(cols[0], "dispatch") == 0) {
            v->kind = KIND_DISPATCH;
            v->expected_exit = 0;
        } else if (strcmp(cols[0], "error") == 0) {
            v->kind = KIND_ERROR;
            v->expected_exit = 2;
        } else {
            fprintf(stderr, "unknown kind: %s\n", cols[0]);
            exit(1);
        }

        size_t argc = (size_t)strtoull(cols[2], NULL, 10);
        if (ncols != 3 + argc) {
            fprintf(stderr, "argc mismatch on row %zu\n", sched.count - 1);
            exit(1);
        }
        v->argc = argc + 1;
        v->argv = (char **)calloc(v->argc + 1, sizeof(char *));
        v->argv[0] = xstrdup("htool");
        for (size_t i = 0; i < argc; i++) {
            v->argv[i + 1] = xstrdup(cols[3 + i]);
        }

        size_t env_cap = 16;
        v->envp = (char **)calloc(env_cap, sizeof(char *));
        v->envp[v->envc++] = xstrdup("LC_ALL=C");
        if (strcmp(cols[1], "-") != 0) {
            char *ep = cols[1];
            while (*ep != '\0') {
                char *comma = strchr(ep, ',');
                if (comma) {
                    *comma = '\0';
                }
                if (v->envc + 2 >= env_cap) {
                    env_cap *= 2;
                    v->envp = (char **)realloc(v->envp, env_cap * sizeof(char *));
                }
                v->envp[v->envc++] = xstrdup(ep);
                if (!comma) {
                    break;
                }
                ep = comma + 1;
            }
        }
        v->envp[v->envc] = NULL;

        if (!nl) {
            break;
        }
        p = nl + 1;
    }
    free(buf);
    return sched;
}

typedef struct {
    int exit_code;
    char *out;
    size_t out_len;
    char *err;
    size_t err_len;
} Capture;

static void append_buf(char **buf, size_t *len, size_t *cap, const char *src, size_t n) {
    if (*len + n + 1 > *cap) {
        size_t next = (*cap == 0) ? 1024 : *cap * 2;
        while (next < *len + n + 1) {
            next *= 2;
        }
        *buf = (char *)realloc(*buf, next);
        if (!*buf) {
            perror("realloc");
            exit(1);
        }
        *cap = next;
    }
    memcpy(*buf + *len, src, n);
    *len += n;
    (*buf)[*len] = '\0';
}

static Capture run_capture(const char *binary, const Vector *v) {
    int out_pipe[2], err_pipe[2];
    if (pipe(out_pipe) != 0 || pipe(err_pipe) != 0) {
        perror("pipe");
        exit(1);
    }
    posix_spawn_file_actions_t actions;
    posix_spawn_file_actions_init(&actions);
    posix_spawn_file_actions_addclose(&actions, out_pipe[0]);
    posix_spawn_file_actions_addclose(&actions, err_pipe[0]);
    posix_spawn_file_actions_adddup2(&actions, out_pipe[1], STDOUT_FILENO);
    posix_spawn_file_actions_adddup2(&actions, err_pipe[1], STDERR_FILENO);
    posix_spawn_file_actions_addclose(&actions, out_pipe[1]);
    posix_spawn_file_actions_addclose(&actions, err_pipe[1]);

    pid_t pid = 0;
    int rc = posix_spawn(&pid, binary, &actions, NULL, v->argv, v->envp);
    posix_spawn_file_actions_destroy(&actions);
    close(out_pipe[1]);
    close(err_pipe[1]);
    if (rc != 0) {
        fprintf(stderr, "posix_spawn(%s) failed: %s\n", binary, strerror(rc));
        exit(1);
    }

    Capture cap;
    memset(&cap, 0, sizeof(cap));
    size_t out_cap = 0, err_cap = 0;
    cap.out = (char *)calloc(1, 1);
    cap.err = (char *)calloc(1, 1);
    out_cap = 1;
    err_cap = 1;

    struct pollfd pfds[2];
    pfds[0].fd = out_pipe[0];
    pfds[0].events = POLLIN;
    pfds[1].fd = err_pipe[0];
    pfds[1].events = POLLIN;
    int open_fds = 2;
    char tmp[4096];

    while (open_fds > 0) {
        int pr = poll(pfds, 2, -1);
        if (pr < 0) {
            if (errno == EINTR) {
                continue;
            }
            perror("poll");
            exit(1);
        }
        for (int k = 0; k < 2; k++) {
            if (pfds[k].fd < 0) {
                continue;
            }
            if (pfds[k].revents & (POLLIN | POLLHUP | POLLERR)) {
                ssize_t n = read(pfds[k].fd, tmp, sizeof(tmp));
                if (n > 0) {
                    if (k == 0) {
                        append_buf(&cap.out, &cap.out_len, &out_cap, tmp, (size_t)n);
                    } else {
                        append_buf(&cap.err, &cap.err_len, &err_cap, tmp, (size_t)n);
                    }
                } else if (n == 0 || (n < 0 && errno != EINTR)) {
                    close(pfds[k].fd);
                    pfds[k].fd = -1;
                    open_fds--;
                }
            }
        }
    }

    int status = 0;
    while (waitpid(pid, &status, 0) < 0) {
        if (errno != EINTR) {
            perror("waitpid");
            exit(1);
        }
    }
    cap.exit_code = WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status);
    return cap;
}

static void free_capture(Capture *c) {
    free(c->out);
    free(c->err);
}

static int cmd_oracle(const char *sched_path, const char *hirsel_bin, const char *clap_bin) {
    Schedule sched = load_schedule(sched_path);
    Sha256 oracle_sha;
    sha256_init(&oracle_sha);
    size_t n_ver = 0, n_help = 0, n_disp = 0, n_err = 0;

    for (size_t i = 0; i < sched.count; i++) {
        const Vector *v = &sched.items[i];
        Capture h = run_capture(hirsel_bin, v);
        Capture c = run_capture(clap_bin, v);

        if (h.exit_code != v->expected_exit || c.exit_code != v->expected_exit) {
            fprintf(stderr, "vector %zu exit mismatch: expected=%d hirsel=%d clap=%d\n",
                    i, v->expected_exit, h.exit_code, c.exit_code);
            fprintf(stderr, "  hirsel stdout: %s\n  hirsel stderr: %s\n", h.out, h.err);
            fprintf(stderr, "  clap   stdout: %s\n  clap   stderr: %s\n", c.out, c.err);
            return 1;
        }
        if (v->kind == KIND_VERSION || v->kind == KIND_DISPATCH) {
            if (h.err_len != 0 || c.err_len != 0) {
                fprintf(stderr, "vector %zu unexpected stderr: hirsel='%s' clap='%s'\n", i, h.err, c.err);
                return 1;
            }
            if (h.out_len != c.out_len || memcmp(h.out, c.out, h.out_len) != 0) {
                fprintf(stderr, "vector %zu stdout mismatch:\n  hirsel(%zu): %s\n  clap  (%zu): %s\n",
                        i, h.out_len, h.out, c.out_len, c.out);
                return 1;
            }
            if (v->kind == KIND_VERSION) {
                n_ver++;
            } else {
                n_disp++;
            }
            char hdr[32];
            int hn = snprintf(hdr, sizeof(hdr), "%d\t", h.exit_code);
            sha256_update(&oracle_sha, hdr, (size_t)hn);
            sha256_update(&oracle_sha, h.out, h.out_len);
        } else if (v->kind == KIND_HELP) {
            if (h.err_len != 0 || c.err_len != 0) {
                fprintf(stderr, "vector %zu help unexpected stderr\n", i);
                return 1;
            }
            if (h.out_len == 0 || !strstr(h.out, "Usage: htool") ||
                c.out_len == 0 || !strstr(c.out, "Usage: htool")) {
                fprintf(stderr, "vector %zu invalid help output\n", i);
                return 1;
            }
            n_help++;
            sha256_update(&oracle_sha, "0\thelp\t1\n", 9);
        } else {
            if (h.out_len != 0 || c.out_len != 0) {
                fprintf(stderr, "vector %zu error unexpected stdout\n", i);
                return 1;
            }
            if (h.err_len == 0 || !strstr(h.err, "error:") ||
                c.err_len == 0 || !strstr(c.err, "error:")) {
                fprintf(stderr, "vector %zu missing structured error diagnostic:\n  hirsel: %s\n  clap: %s\n",
                        i, h.err, c.err);
                return 1;
            }
            n_err++;
            sha256_update(&oracle_sha, "2\terror\t1\n", 10);
        }
        free_capture(&h);
        free_capture(&c);
    }

    char digest_hex[65];
    sha256_final_hex(&oracle_sha, digest_hex);
    printf("{\"ok\":true,\"vectors\":%zu,\"version\":%zu,\"help\":%zu,\"dispatch\":%zu,\"error\":%zu,\"schedule_sha256\":\"%s\",\"oracle_digest\":\"%s\"}\n",
           sched.count, n_ver, n_help, n_disp, n_err, sched.sha256, digest_hex);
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

static int cmd_bench(const char *sched_path, const char *binary, uint64_t rounds,
                     const char *ctl, const char *ack) {
    Schedule sched = load_schedule(sched_path);
    uint64_t total = sched.count * rounds;
    uint64_t *latencies = (uint64_t *)malloc(total * sizeof(uint64_t));
    uint8_t *exits = (uint8_t *)malloc(total);
    if (!latencies || !exits) {
        perror("malloc");
        exit(1);
    }

    int devnull = open("/dev/null", O_WRONLY);
    if (devnull < 0) {
        perror("open /dev/null");
        exit(1);
    }
    posix_spawn_file_actions_t actions;
    posix_spawn_file_actions_init(&actions);
    posix_spawn_file_actions_adddup2(&actions, devnull, STDOUT_FILENO);
    posix_spawn_file_actions_adddup2(&actions, devnull, STDERR_FILENO);

    int use_fifo = 0;
    if (ctl && ack) {
        struct stat st1, st2;
        if (stat(ctl, &st1) == 0 && stat(ack, &st2) == 0) {
            use_fifo = 1;
        }
    }

    uint64_t idx = 0;
    uint64_t total_ns = 0;
    long max_rss_kb = 0;

    if (use_fifo) {
        perf_toggle(ctl, ack, "enable\n");
    }
    for (uint64_t r = 0; r < rounds; r++) {
        for (size_t i = 0; i < sched.count; i++) {
            const Vector *v = &sched.items[i];
            uint64_t t0 = mono_ns();
            pid_t pid = 0;
            int rc = posix_spawn(&pid, binary, &actions, NULL, v->argv, v->envp);
            if (rc != 0) {
                fprintf(stderr, "posix_spawn failed: %s\n", strerror(rc));
                return 1;
            }
            int status = 0;
            struct rusage ru;
            while (wait4(pid, &status, 0, &ru) < 0) {
                if (errno != EINTR) {
                    perror("wait4");
                    return 1;
                }
            }
            uint64_t dt = mono_ns() - t0;
            if (!WIFEXITED(status) || WEXITSTATUS(status) != v->expected_exit) {
                fprintf(stderr, "vector %zu exited unexpectedly: status=%d expected=%d\n",
                        i, status, v->expected_exit);
                return 1;
            }
            latencies[idx] = dt;
            exits[idx] = (uint8_t)WEXITSTATUS(status);
            idx++;
            total_ns += dt;
            if (ru.ru_maxrss > max_rss_kb) {
                max_rss_kb = ru.ru_maxrss;
            }
        }
    }
    if (use_fifo) {
        perf_toggle(ctl, ack, "disable\n");
    }

    posix_spawn_file_actions_destroy(&actions);
    close(devnull);

    qsort(latencies, (size_t)total, sizeof(uint64_t), cmp_u64);
    uint64_t median_ns = latencies[total / 2];
    uint64_t p99_idx = (total * 99) / 100;
    if (p99_idx >= total) {
        p99_idx = total - 1;
    }
    uint64_t p99_ns = latencies[p99_idx];
    uint64_t peak_rss_bytes = (uint64_t)max_rss_kb * 1024ull;

    Sha256 esha;
    sha256_init(&esha);
    sha256_update(&esha, exits, (size_t)total);
    char exit_digest[65];
    sha256_final_hex(&esha, exit_digest);

    printf("{\"vectors\":%zu,\"rounds\":%llu,\"units\":%llu,\"kernel_ns\":%llu,\"median_ns\":%llu,\"p99_ns\":%llu,\"peak_rss_bytes\":%llu,\"schedule_sha256\":\"%s\",\"exit_digest\":\"%s\"}\n",
           sched.count,
           (unsigned long long)rounds,
           (unsigned long long)total,
           (unsigned long long)total_ns,
           (unsigned long long)median_ns,
           (unsigned long long)p99_ns,
           (unsigned long long)peak_rss_bytes,
           sched.sha256,
           exit_digest);

    free(latencies);
    free(exits);
    return 0;
}

int main(int argc, char **argv) {
    if (argc >= 5 && strcmp(argv[1], "oracle") == 0) {
        return cmd_oracle(argv[2], argv[3], argv[4]);
    }
    if (argc >= 5 && strcmp(argv[1], "bench") == 0) {
        uint64_t rounds = strtoull(argv[4], NULL, 10);
        const char *ctl = NULL, *ack = NULL;
        if (argc >= 8 && strcmp(argv[5], "--perf-fifo") == 0) {
            ctl = argv[6];
            ack = argv[7];
        }
        return cmd_bench(argv[2], argv[3], rounds, ctl, ack);
    }
    fprintf(stderr, "usage:\n  driver oracle <schedule.tsv> <hirsel-bin> <clap-bin>\n  driver bench <schedule.tsv> <binary> <rounds> [--perf-fifo <ctl> <ack>]\n");
    return 2;
}
