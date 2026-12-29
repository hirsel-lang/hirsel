#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <spawn.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

extern char **environ;

typedef struct {
    uint32_t state[8];
    uint8_t buf[64];
    uint64_t total;
    size_t used;
} Sha256;

static uint32_t rotr32(uint32_t x, int n) {
    return (x >> n) | (x << (32 - n));
}

static void sha256_init(Sha256 *ctx) {
    ctx->state[0] = 0x6a09e667u;
    ctx->state[1] = 0xbb67ae85u;
    ctx->state[2] = 0x3c6ef372u;
    ctx->state[3] = 0xa54ff53au;
    ctx->state[4] = 0x510e527fu;
    ctx->state[5] = 0x9b05688cu;
    ctx->state[6] = 0x1f83d9abu;
    ctx->state[7] = 0x5be0cd19u;
    ctx->total = 0;
    ctx->used = 0;
}

static void sha256_block(Sha256 *ctx, const uint8_t block[64]) {
    static const uint32_t k[64] = {
        0x428a2f98u, 0x71374491u, 0xb5c0fbcfu, 0xe9b5dba5u,
        0x3956c25bu, 0x59f111f1u, 0x923f82a4u, 0xab1c5ed5u,
        0xd807aa98u, 0x12835b01u, 0x243185beu, 0x550c7dc3u,
        0x72be5d74u, 0x80deb1feu, 0x9bdc06a7u, 0xc19bf174u,
        0xe49b69c1u, 0xefbe4786u, 0x0fc19dc6u, 0x240ca1ccu,
        0x2de92c6fu, 0x4a7484aau, 0x5cb0a9dcu, 0x76f988dau,
        0x983e5152u, 0xa831c66du, 0xb00327c8u, 0xbf597fc7u,
        0xc6e00bf3u, 0xd5a79147u, 0x06ca6351u, 0x14292967u,
        0x27b70a85u, 0x2e1b2138u, 0x4d2c6dfcu, 0x53380d13u,
        0x650a7354u, 0x766a0abbu, 0x81c2c92eu, 0x92722c85u,
        0xa2bfe8a1u, 0xa81a664bu, 0xc24b8b70u, 0xc76c51a3u,
        0xd192e819u, 0xd6990624u, 0xf40e3585u, 0x106aa070u,
        0x19a4c116u, 0x1e376c08u, 0x2748774cu, 0x34b0bcb5u,
        0x391c0cb3u, 0x4ed8aa4au, 0x5b9cca4fu, 0x682e6ff3u,
        0x748f82eeu, 0x78a5636fu, 0x84c87814u, 0x8cc70208u,
        0x90befffau, 0xa4506cebu, 0xbef9a3f7u, 0xc67178f2u,
    };
    uint32_t w[64];
    for (int i = 0; i < 16; i++) {
        w[i] = ((uint32_t)block[i * 4] << 24) |
               ((uint32_t)block[i * 4 + 1] << 16) |
               ((uint32_t)block[i * 4 + 2] << 8) |
               ((uint32_t)block[i * 4 + 3]);
    }
    for (int i = 16; i < 64; i++) {
        uint32_t s0 = rotr32(w[i - 15], 7) ^ rotr32(w[i - 15], 18) ^ (w[i - 15] >> 3);
        uint32_t s1 = rotr32(w[i - 2], 17) ^ rotr32(w[i - 2], 19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16] + s0 + w[i - 7] + s1;
    }
    uint32_t a = ctx->state[0], b = ctx->state[1], c = ctx->state[2], d = ctx->state[3];
    uint32_t e = ctx->state[4], f = ctx->state[5], g = ctx->state[6], h = ctx->state[7];
    for (int i = 0; i < 64; i++) {
        uint32_t s1 = rotr32(e, 6) ^ rotr32(e, 11) ^ rotr32(e, 25);
        uint32_t ch = (e & f) ^ ((~e) & g);
        uint32_t temp1 = h + s1 + ch + k[i] + w[i];
        uint32_t s0 = rotr32(a, 2) ^ rotr32(a, 13) ^ rotr32(a, 22);
        uint32_t maj = (a & b) ^ (a & c) ^ (b & c);
        uint32_t temp2 = s0 + maj;
        h = g; g = f; f = e; e = d + temp1;
        d = c; c = b; b = a; a = temp1 + temp2;
    }
    ctx->state[0] += a; ctx->state[1] += b; ctx->state[2] += c; ctx->state[3] += d;
    ctx->state[4] += e; ctx->state[5] += f; ctx->state[6] += g; ctx->state[7] += h;
}

static void sha256_update(Sha256 *ctx, const uint8_t *data, size_t len) {
    ctx->total += len;
    while (len > 0) {
        size_t take = 64 - ctx->used;
        if (take > len) take = len;
        memcpy(ctx->buf + ctx->used, data, take);
        ctx->used += take;
        data += take;
        len -= take;
        if (ctx->used == 64) {
            sha256_block(ctx, ctx->buf);
            ctx->used = 0;
        }
    }
}

static void sha256_final_hex(Sha256 *ctx, char hex[65]) {
    uint64_t bits = ctx->total * 8u;
    uint8_t pad = 0x80u;
    sha256_update(ctx, &pad, 1);
    uint8_t zero = 0;
    while (ctx->used != 56) sha256_update(ctx, &zero, 1);
    uint8_t lenbuf[8];
    for (int i = 0; i < 8; i++) lenbuf[i] = (uint8_t)(bits >> (56 - i * 8));
    sha256_update(ctx, lenbuf, 8);
    static const char digits[] = "0123456789abcdef";
    for (int i = 0; i < 8; i++) {
        uint32_t v = ctx->state[i];
        for (int j = 0; j < 8; j++) {
            hex[i * 8 + j] = digits[(v >> (28 - j * 4)) & 0xfu];
        }
    }
    hex[64] = '\0';
}

static void die(const char *msg) {
    fprintf(stderr, "driver: %s\n", msg);
    exit(2);
}

static uint64_t mono_ns(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) die("clock_gettime failed");
    return (uint64_t)ts.tv_sec * 1000000000ull + (uint64_t)ts.tv_nsec;
}

static uint64_t preload_file(const char *path) {
    int fd = open(path, O_RDONLY);
    if (fd < 0) {
        fprintf(stderr, "driver: cannot open %s: %s\n", path, strerror(errno));
        exit(2);
    }
    uint8_t buf[65536];
    uint64_t total = 0;
    volatile uint8_t sink = 0;
    for (;;) {
        ssize_t n = read(fd, buf, sizeof(buf));
        if (n < 0) {
            if (errno == EINTR) continue;
            die("read failed during preload");
        }
        if (n == 0) break;
        sink ^= buf[0] ^ buf[n - 1];
        total += (uint64_t)n;
    }
    (void)sink;
    close(fd);
    return total;
}

static void read_filter(const char *path, char *out, size_t cap) {
    int fd = open(path, O_RDONLY);
    if (fd < 0) {
        fprintf(stderr, "driver: cannot open filter %s: %s\n", path, strerror(errno));
        exit(2);
    }
    size_t used = 0;
    for (;;) {
        if (used + 1 >= cap) die("filter too large");
        ssize_t n = read(fd, out + used, cap - 1 - used);
        if (n < 0) {
            if (errno == EINTR) continue;
            die("read filter failed");
        }
        if (n == 0) break;
        used += (size_t)n;
    }
    close(fd);
    while (used > 0 && (out[used - 1] == '\n' || out[used - 1] == '\r')) {
        used--;
    }
    out[used] = '\0';
    if (used == 0) die("empty filter");
}

static void perf_toggle(int argc, char **argv, int at, const char *command) {
    if (argc < at + 2) return;
    int out = open(argv[at], O_WRONLY);
    int in = open(argv[at + 1], O_RDONLY);
    ssize_t size = (ssize_t)strlen(command);
    char got[5] = {0};
    if (out < 0 || in < 0 || write(out, command, (size_t)size) != size) abort();
    for (ssize_t n = 0; n < 5;) {
        ssize_t more = read(in, got + n, (size_t)(5 - n));
        if (more <= 0) abort();
        n += more;
    }
    if (memcmp(got, "ack\n", 5) != 0) abort();
    close(out);
    close(in);
}

typedef struct {
    const char *name;
    const char *input_file;
    int null_input;
} CaseSpec;

static const CaseSpec CASES[] = {
    {"stream-project", "stream_65536.ndjson", 0},
    {"stream-select",  "stream_65536.ndjson", 0},
    {"stream-reduce",  "stream_65536.ndjson", 1},
    {"array-filter",   "array_32768.json",    0},
    {"array-map",      "array_32768.json",    0},
    {"array-reduce",   "array_32768.json",    0},
    {"deep-update",    "array_8192.json",     0},
    {"recursive",      "array_8192.json",     0},
    {"rebuild",        "array_8192.json",     0},
    {"flatten",        "array_8192.json",     0},
    {"group",          "array_16384.json",    0},
    {"sort",           "array_16384.json",    0},
    {"unique",         "array_16384.json",    0},
    {"strings",        "array_8192.json",     0},
    {"test",           "array_8192.json",     0},
    {"match",          "array_8192.json",     0},
    {"replace",        "array_8192.json",     0},
};
static const size_t NUM_CASES = sizeof(CASES) / sizeof(CASES[0]);

static const char *BAD_FILTERS[] = {
    "bad-unclosed-bracket",
    "bad-missing-rhs",
    "bad-double-op",
    "bad-empty-def",
    "bad-unclosed-if",
};
static const size_t NUM_BAD_FILTERS = sizeof(BAD_FILTERS) / sizeof(BAD_FILTERS[0]);

static const char *BAD_INPUTS[] = {
    "bad_syntax.json",
    "bad_trunc_array.json",
    "bad_unterminated_str.json",
    "bad_literal.json",
    "bad_trailing.json",
};
static const size_t NUM_BAD_INPUTS = sizeof(BAD_INPUTS) / sizeof(BAD_INPUTS[0]);

static const CaseSpec *find_case(const char *name) {
    for (size_t i = 0; i < NUM_CASES; i++) {
        if (strcmp(CASES[i].name, name) == 0) return &CASES[i];
    }
    fprintf(stderr, "driver: unknown case %s\n", name);
    exit(2);
}

typedef struct {
    int exit_code;
    uint64_t elapsed_ns;
    uint8_t *bytes;
    size_t len;
    char sha256[65];
} ExecResult;

static ExecResult spawn_engine(
    const char *bin_path,
    const char *filter,
    const char *input_rel,
    int null_input,
    int suppress_stderr,
    int capture_bytes,
    int argc,
    char **argv,
    int fifo_arg
) {
    int out_fd = memfd_create("jq_out", 0);
    if (out_fd < 0) die("memfd_create failed");
    int devnull = open("/dev/null", O_RDWR);
    if (devnull < 0) die("open /dev/null failed");

    if (setenv("LC_ALL", "C", 1) != 0) die("setenv LC_ALL failed");

    posix_spawn_file_actions_t actions;
    if (posix_spawn_file_actions_init(&actions) != 0) die("spawn actions init");
    if (posix_spawn_file_actions_adddup2(&actions, devnull, STDIN_FILENO) != 0) die("dup2 stdin");
    if (posix_spawn_file_actions_adddup2(&actions, out_fd, STDOUT_FILENO) != 0) die("dup2 stdout");
    if (suppress_stderr) {
        if (posix_spawn_file_actions_adddup2(&actions, devnull, STDERR_FILENO) != 0) die("dup2 stderr");
    }

    char *spawn_argv[6];
    int k = 0;
    spawn_argv[k++] = (char *)bin_path;
    spawn_argv[k++] = (char *)"-c";
    if (null_input) spawn_argv[k++] = (char *)"-n";
    spawn_argv[k++] = (char *)filter;
    spawn_argv[k++] = (char *)input_rel;
    spawn_argv[k] = NULL;

    perf_toggle(argc, argv, fifo_arg, "enable\n");
    uint64_t t0 = mono_ns();
    pid_t pid = 0;
    int rc = posix_spawn(&pid, bin_path, &actions, NULL, spawn_argv, environ);
    if (rc != 0) {
        fprintf(stderr, "driver: posix_spawn %s failed: %s\n", bin_path, strerror(rc));
        exit(2);
    }
    int status = 0;
    while (waitpid(pid, &status, 0) < 0) {
        if (errno != EINTR) die("waitpid failed");
    }
    uint64_t t1 = mono_ns();
    perf_toggle(argc, argv, fifo_arg, "disable\n");

    posix_spawn_file_actions_destroy(&actions);
    close(devnull);

    ExecResult res;
    memset(&res, 0, sizeof(res));
    res.elapsed_ns = t1 - t0;
    if (WIFEXITED(status)) {
        res.exit_code = WEXITSTATUS(status);
    } else if (WIFSIGNALED(status)) {
        res.exit_code = 128 + WTERMSIG(status);
    } else {
        res.exit_code = 1;
    }

    struct stat st;
    if (fstat(out_fd, &st) != 0) die("fstat out_fd failed");
    res.len = (size_t)st.st_size;
    if (lseek(out_fd, 0, SEEK_SET) != 0) die("lseek out_fd failed");

    Sha256 sha;
    sha256_init(&sha);
    if (capture_bytes) {
        res.bytes = (uint8_t *)malloc(res.len > 0 ? res.len : 1);
        if (!res.bytes) die("malloc failed");
        size_t off = 0;
        while (off < res.len) {
            ssize_t n = read(out_fd, res.bytes + off, res.len - off);
            if (n < 0) {
                if (errno == EINTR) continue;
                die("read out_fd failed");
            }
            if (n == 0) break;
            off += (size_t)n;
        }
        if (off != res.len) die("short read out_fd");
        sha256_update(&sha, res.bytes, res.len);
    } else {
        uint8_t buf[65536];
        size_t total = 0;
        for (;;) {
            ssize_t n = read(out_fd, buf, sizeof(buf));
            if (n < 0) {
                if (errno == EINTR) continue;
                die("read out_fd failed");
            }
            if (n == 0) break;
            sha256_update(&sha, buf, (size_t)n);
            total += (size_t)n;
        }
        res.len = total;
    }
    close(out_fd);
    sha256_final_hex(&sha, res.sha256);
    return res;
}

static void resolve_abs(const char *path, char out[4096]) {
    if (!realpath(path, out)) {
        fprintf(stderr, "driver: cannot resolve %s: %s\n", path, strerror(errno));
        exit(2);
    }
}

static void cmd_run(int argc, char **argv) {
    if (argc < 5) die("usage: driver run CASE ENGINE_BIN SETUP_DIR [perf.ctl perf.ack]");
    const CaseSpec *spec = find_case(argv[2]);
    char bin_abs[4096];
    resolve_abs(argv[3], bin_abs);
    const char *setup_dir = argv[4];

    char filter_path[4096], input_path[4096];
    snprintf(filter_path, sizeof(filter_path), "%s/filters/%s.jq", setup_dir, spec->name);
    snprintf(input_path, sizeof(input_path), "%s/%s", setup_dir, spec->input_file);

    char filter[4096];
    read_filter(filter_path, filter, sizeof(filter));
    uint64_t in_bytes = preload_file(input_path);

    if (chdir(setup_dir) != 0) die("chdir setup_dir failed");

    ExecResult res = spawn_engine(
        bin_abs, filter, spec->input_file, spec->null_input,
        0, 0, argc, argv, 5
    );
    if (res.exit_code != 0) {
        fprintf(stderr, "driver: %s failed on %s with exit %d\n", bin_abs, spec->name, res.exit_code);
        exit(1);
    }
    printf("{\"case\":\"%s\",\"in_bytes\":%llu,\"out_bytes\":%llu,\"digest\":\"%s\",\"kernel_ns\":%llu}\n",
           spec->name,
           (unsigned long long)in_bytes,
           (unsigned long long)res.len,
           res.sha256,
           (unsigned long long)res.elapsed_ns);
}

static void compare_bytes(const char *case_name, const char *a_name, const ExecResult *a,
                          const char *b_name, const ExecResult *b) {
    if (a->exit_code != 0 || b->exit_code != 0) {
        fprintf(stderr, "driver: %s nonzero exit (%s=%d, %s=%d)\n",
                case_name, a_name, a->exit_code, b_name, b->exit_code);
        exit(1);
    }
    if (a->len == 0) {
        fprintf(stderr, "driver: %s produced empty output\n", case_name);
        exit(1);
    }
    if (a->len != b->len || memcmp(a->bytes, b->bytes, a->len) != 0) {
        size_t min_len = a->len < b->len ? a->len : b->len;
        size_t diff_at = min_len;
        for (size_t i = 0; i < min_len; i++) {
            if (a->bytes[i] != b->bytes[i]) {
                diff_at = i;
                break;
            }
        }
        fprintf(stderr,
                "driver: %s byte mismatch (%s len=%zu sha=%s vs %s len=%zu sha=%s; first diff at %zu)\n",
                case_name, a_name, a->len, a->sha256, b_name, b->len, b->sha256, diff_at);
        exit(1);
    }
}

static void cmd_check(int argc, char **argv) {
    if (argc < 5) die("usage: driver check HJQ_BIN JAQ_BIN SETUP_DIR [JQ_BIN]");
    char hjq_abs[4096], jaq_abs[4096], jq_abs[4096];
    resolve_abs(argv[2], hjq_abs);
    resolve_abs(argv[3], jaq_abs);
    const char *setup_dir = argv[4];
    int has_jq = 0;
    if (argc >= 6 && argv[5][0] != '\0') {
        resolve_abs(argv[5], jq_abs);
        has_jq = 1;
    }

    if (chdir(setup_dir) != 0) die("chdir setup_dir failed");

    for (size_t i = 0; i < NUM_CASES; i++) {
        const CaseSpec *spec = &CASES[i];
        char filter_path[4096], filter[4096];
        snprintf(filter_path, sizeof(filter_path), "filters/%s.jq", spec->name);
        read_filter(filter_path, filter, sizeof(filter));
        uint64_t in_bytes = preload_file(spec->input_file);

        ExecResult hjq_res = spawn_engine(hjq_abs, filter, spec->input_file, spec->null_input, 0, 1, 0, NULL, 999);
        ExecResult jaq_res = spawn_engine(jaq_abs, filter, spec->input_file, spec->null_input, 0, 1, 0, NULL, 999);
        compare_bytes(spec->name, "hjq", &hjq_res, "jaq", &jaq_res);

        if (has_jq) {
            ExecResult jq_res = spawn_engine(jq_abs, filter, spec->input_file, spec->null_input, 0, 1, 0, NULL, 999);
            compare_bytes(spec->name, "hjq", &hjq_res, "jq", &jq_res);
            free(jq_res.bytes);
        }

        printf("%s %llu %llu %s\n",
               spec->name,
               (unsigned long long)in_bytes,
               (unsigned long long)hjq_res.len,
               hjq_res.sha256);
        free(hjq_res.bytes);
        free(jaq_res.bytes);
    }

    size_t neg_ok = 0;
    for (size_t i = 0; i < NUM_BAD_FILTERS; i++) {
        char filter_path[4096], filter[4096];
        snprintf(filter_path, sizeof(filter_path), "filters/%s.jq", BAD_FILTERS[i]);
        read_filter(filter_path, filter, sizeof(filter));
        ExecResult hjq_res = spawn_engine(hjq_abs, filter, "array_8192.json", 0, 1, 0, 0, NULL, 999);
        ExecResult jaq_res = spawn_engine(jaq_abs, filter, "array_8192.json", 0, 1, 0, 0, NULL, 999);
        if (hjq_res.exit_code == 0 || jaq_res.exit_code == 0) {
            fprintf(stderr, "driver: negative filter %s exited zero (hjq=%d, jaq=%d)\n",
                    BAD_FILTERS[i], hjq_res.exit_code, jaq_res.exit_code);
            exit(1);
        }
        if (has_jq) {
            ExecResult jq_res = spawn_engine(jq_abs, filter, "array_8192.json", 0, 1, 0, 0, NULL, 999);
            if (jq_res.exit_code == 0) {
                fprintf(stderr, "driver: negative filter %s exited zero on jq\n", BAD_FILTERS[i]);
                exit(1);
            }
        }
        neg_ok++;
    }

    for (size_t i = 0; i < NUM_BAD_INPUTS; i++) {
        ExecResult hjq_res = spawn_engine(hjq_abs, ".", BAD_INPUTS[i], 0, 1, 0, 0, NULL, 999);
        ExecResult jaq_res = spawn_engine(jaq_abs, ".", BAD_INPUTS[i], 0, 1, 0, 0, NULL, 999);
        if (hjq_res.exit_code == 0 || jaq_res.exit_code == 0) {
            fprintf(stderr, "driver: negative input %s exited zero (hjq=%d, jaq=%d)\n",
                    BAD_INPUTS[i], hjq_res.exit_code, jaq_res.exit_code);
            exit(1);
        }
        if (has_jq) {
            ExecResult jq_res = spawn_engine(jq_abs, ".", BAD_INPUTS[i], 0, 1, 0, 0, NULL, 999);
            if (jq_res.exit_code == 0) {
                fprintf(stderr, "driver: negative input %s exited zero on jq\n", BAD_INPUTS[i]);
                exit(1);
            }
        }
        neg_ok++;
    }

    printf("negative-cases %zu ok\n", neg_ok);
}

int main(int argc, char **argv) {
    if (argc < 2) die("expected run or check");
    if (strcmp(argv[1], "run") == 0) {
        cmd_run(argc, argv);
        return 0;
    }
    if (strcmp(argv[1], "check") == 0) {
        cmd_check(argc, argv);
        return 0;
    }
    die("unknown subcommand");
    return 2;
}
