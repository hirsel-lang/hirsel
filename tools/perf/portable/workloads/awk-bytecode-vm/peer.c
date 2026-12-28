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
    fprintf(stderr, "peer: %s\n", msg);
    exit(2);
}

static uint64_t preload_file(const char *path) {
    int fd = open(path, O_RDONLY);
    if (fd < 0) die(path);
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

static uint64_t mono_ns(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) die("clock_gettime failed");
    return (uint64_t)ts.tv_sec * 1000000000ull + (uint64_t)ts.tv_nsec;
}

static const char *case_stem(const char *name) {
    if (strcmp(name, "log-agg") == 0) return "log_agg";
    if (strcmp(name, "regex-gsub") == 0) return "regex_gsub";
    if (strcmp(name, "expr-eval") == 0) return "expr_eval";
    if (strcmp(name, "tsv-join") == 0) return "tsv_join";
    if (strcmp(name, "window-stats") == 0) return "window_stats";
    if (strcmp(name, "str-build") == 0) return "str_build";
    die("unknown case");
    return NULL;
}

static void run_one(
    const char *case_name,
    const char *setup_dir,
    int write_out_file,
    int argc,
    char **argv,
    int fifo_arg
) {
    const char *stem = case_stem(case_name);
    char mawk_bin[1024], prog_path[1024], input_path[1024];
    snprintf(mawk_bin, sizeof(mawk_bin), "%s/mawk", setup_dir);
    snprintf(prog_path, sizeof(prog_path), "%s/programs/%s.awk", setup_dir, stem);
    snprintf(input_path, sizeof(input_path), "%s/%s.txt", setup_dir, stem);

    preload_file(prog_path);
    uint64_t in_bytes = preload_file(input_path);

    int out_fd = memfd_create("mawk_out", 0);
    if (out_fd < 0) die("memfd_create failed");

    if (setenv("LC_ALL", "C", 1) != 0) die("setenv LC_ALL failed");

    posix_spawn_file_actions_t actions;
    if (posix_spawn_file_actions_init(&actions) != 0) die("spawn actions init");
    if (posix_spawn_file_actions_adddup2(&actions, out_fd, STDOUT_FILENO) != 0) die("spawn dup2");

    char *spawn_argv[5];
    spawn_argv[0] = mawk_bin;
    spawn_argv[1] = (char *)"-f";
    spawn_argv[2] = prog_path;
    spawn_argv[3] = input_path;
    spawn_argv[4] = NULL;

    perf_toggle(argc, argv, fifo_arg, "enable\n");
    uint64_t t0 = mono_ns();
    pid_t pid = 0;
    int rc = posix_spawn(&pid, mawk_bin, &actions, NULL, spawn_argv, environ);
    if (rc != 0) die("posix_spawn mawk failed");
    int status = 0;
    while (waitpid(pid, &status, 0) < 0) {
        if (errno != EINTR) die("waitpid failed");
    }
    uint64_t t1 = mono_ns();
    perf_toggle(argc, argv, fifo_arg, "disable\n");

    posix_spawn_file_actions_destroy(&actions);
    if (!WIFEXITED(status) || WEXITSTATUS(status) != 0) {
        fprintf(stderr, "peer: mawk failed for %s (status=%d)\n", case_name, status);
        exit(1);
    }

    if (lseek(out_fd, 0, SEEK_SET) != 0) die("lseek out_fd failed");
    int dump_fd = -1;
    if (write_out_file) {
        char dump_path[1024];
        snprintf(dump_path, sizeof(dump_path), "%s/%s.mawk.out", setup_dir, stem);
        dump_fd = open(dump_path, O_WRONLY | O_CREAT | O_TRUNC, 0644);
        if (dump_fd < 0) die("open dump file failed");
    }

    Sha256 sha;
    sha256_init(&sha);
    uint8_t buf[65536];
    uint64_t out_bytes = 0;
    for (;;) {
        ssize_t n = read(out_fd, buf, sizeof(buf));
        if (n < 0) {
            if (errno == EINTR) continue;
            die("read out_fd failed");
        }
        if (n == 0) break;
        sha256_update(&sha, buf, (size_t)n);
        out_bytes += (uint64_t)n;
        if (dump_fd >= 0) {
            ssize_t off = 0;
            while (off < n) {
                ssize_t w = write(dump_fd, buf + off, (size_t)(n - off));
                if (w < 0) {
                    if (errno == EINTR) continue;
                    die("write dump failed");
                }
                off += w;
            }
        }
    }
    if (dump_fd >= 0) close(dump_fd);
    close(out_fd);

    char hex[65];
    sha256_final_hex(&sha, hex);

    if (write_out_file) {
        printf("%s %llu %llu %s\n", case_name, (unsigned long long)in_bytes,
               (unsigned long long)out_bytes, hex);
    } else {
        printf("{\"case\":\"%s\",\"in_bytes\":%llu,\"out_bytes\":%llu,\"digest\":\"%s\",\"kernel_ns\":%llu}\n",
               case_name, (unsigned long long)in_bytes, (unsigned long long)out_bytes,
               hex, (unsigned long long)(t1 - t0));
    }
}

int main(int argc, char **argv) {
    if (argc < 2) return 2;
    if (strcmp(argv[1], "check") == 0) {
        const char *setup_dir = argc >= 3 ? argv[2] : ".";
        static const char *const cases[6] = {
            "log-agg", "regex-gsub", "expr-eval", "tsv-join", "window-stats", "str-build"
        };
        for (int i = 0; i < 6; i++) {
            run_one(cases[i], setup_dir, 1, argc, argv, 999);
        }
        return 0;
    }
    if (strcmp(argv[1], "run") == 0) {
        if (argc < 4) return 2;
        run_one(argv[2], argv[3], 0, argc, argv, 4);
        return 0;
    }
    return 2;
}
