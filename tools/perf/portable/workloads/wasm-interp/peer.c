#include "m3_env.h"
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

static int perf_fifo_ready(const char *ctl, const char *ack) {
    struct stat st;
    return ctl && ack && stat(ctl, &st) == 0 && stat(ack, &st) == 0;
}

static int perf_toggle(const char *ctl, const char *ack, const char *cmd) {
    int wfd = open(ctl, O_WRONLY);
    if (wfd < 0) return -1;
    size_t len = strlen(cmd);
    size_t off = 0;
    while (off < len) {
        ssize_t n = write(wfd, cmd + off, len - off);
        if (n <= 0) { close(wfd); return -1; }
        off += (size_t)n;
    }
    if (close(wfd) != 0) return -1;

    int rfd = open(ack, O_RDONLY);
    if (rfd < 0) return -1;
    unsigned char buf[5];
    size_t got = 0;
    while (got < 5) {
        ssize_t n = read(rfd, buf + got, 5 - got);
        if (n <= 0) { close(rfd); return -1; }
        got += (size_t)n;
    }
    if (close(rfd) != 0) return -1;
    if (memcmp(buf, "ack\n\0", 5) != 0) return -1;
    return 0;
}

enum fmt_kind { FMT_RAW = 0, FMT_ZLIB = 1, FMT_GZIP = 2 };

static int parse_format(const char *s, enum fmt_kind *out) {
    if (!strcmp(s, "raw")) { *out = FMT_RAW; return 0; }
    if (!strcmp(s, "zlib")) { *out = FMT_ZLIB; return 0; }
    if (!strcmp(s, "gzip")) { *out = FMT_GZIP; return 0; }
    return -1;
}

static unsigned char *read_all(const char *path, size_t *out_len) {
    FILE *f = fopen(path, "rb");
    if (!f) return NULL;
    if (fseek(f, 0, SEEK_END) != 0) { fclose(f); return NULL; }
    long sz = ftell(f);
    if (sz < 0) { fclose(f); return NULL; }
    rewind(f);
    unsigned char *buf = malloc((size_t)sz + 1);
    if (!buf) { fclose(f); return NULL; }
    if (sz > 0 && fread(buf, 1, (size_t)sz, f) != (size_t)sz) {
        free(buf);
        fclose(f);
        return NULL;
    }
    fclose(f);
    *out_len = (size_t)sz;
    return buf;
}

static uint64_t now(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t)) exit(1);
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

static void check(M3Result err) {
    if (err) {
        fprintf(stderr, "wasm3: %s\n", err);
        exit(1);
    }
}

static uint64_t digest(uint64_t h, const unsigned char *p, size_t n) {
    for (size_t i = 0; i < n; ++i) h = (h ^ p[i]) * UINT64_C(1099511628211);
    return h;
}

int main(int argc, char **argv) {
    if (argc != 5 && (argc != 8 || strcmp(argv[5], "--perf-fifo"))) return 2;
    int translate = !strcmp(argv[1], "translate");
    if (!translate && strcmp(argv[1], "run")) return 2;
    size_t len;
    unsigned char *bytes = read_all(argv[2], &len);
    if (!bytes || len > UINT32_MAX) return 1;
    uint32_t arg = strtoul(argv[3], NULL, 10), result;
    uint64_t units = strtoull(argv[4], NULL, 10);
    if (!units || (translate && units > 4096)) return 2;
    int fifo = argc == 8 && perf_fifo_ready(argv[6], argv[7]);
    IM3Environment env = NULL;
    IM3Runtime rt = NULL;
    IM3Module mod = NULL;
    IM3Function f = NULL;
    uint64_t start = 0, ns = 0;
    if (translate) {
        if (fifo && perf_toggle(argv[6], argv[7], "enable\n")) return 1;
        start = now();
    }
    for (uint64_t i = 0; i < (translate ? units : 1); ++i) {
        if (rt) m3_FreeRuntime(rt);
        if (env) m3_FreeEnvironment(env);
        env = m3_NewEnvironment();
        if (!env || !(rt = m3_NewRuntime(env, 64 * 1024, NULL))) return 1;
        check(m3_ParseModule(env, &mod, bytes, (uint32_t)len));
        check(m3_LoadModule(rt, mod));
        check(m3_CompileModule(mod));
        check(m3_FindFunction(&f, rt, "run"));
        if (m3_GetArgCount(f) != 1 || m3_GetRetCount(f) != 1 ||
            m3_GetArgType(f, 0) != c_m3Type_i32 || m3_GetRetType(f, 0) != c_m3Type_i32) return 1;
    }
    if (translate) {
        ns = now() - start;
        if (fifo && perf_toggle(argv[6], argv[7], "disable\n")) return 1;
    } else {
        if (fifo && perf_toggle(argv[6], argv[7], "enable\n")) return 1;
        start = now();
    }
    check(m3_CallV(f, arg));
    check(m3_GetResultsV(f, &result));
    if (!translate) {
        ns = now() - start;
        if (fifo && perf_toggle(argv[6], argv[7], "disable\n")) return 1;
    }

    size_t size = 0;
    const unsigned char *memory = m3_GetMemory(mod, &size, 0);
    uint64_t seed = UINT64_C(14695981039346656037);
    uint64_t globals = seed;
    for (uint32_t i = 0; i < mod->numGlobals; ++i) {
        M3TaggedValue v = {0};
        check(m3_GetGlobal(&mod->globals[i], &v));
        globals = digest(globals, (const unsigned char *)&v.value, 8);
    }
    printf("{\"input\":\"%016llx\",\"arg\":%u,\"result\":%u,\"bytes\":%zu,"
           "\"memory\":\"%016llx\",\"globals\":\"%016llx\",\"units\":%llu,\"kernel_ns\":%llu}\n",
           (unsigned long long)digest(seed, bytes, len), arg, result, size,
           (unsigned long long)digest(seed, memory, size), (unsigned long long)globals,
           (unsigned long long)units, (unsigned long long)ns);
    m3_FreeRuntime(rt);
    m3_FreeEnvironment(env);
    free(bytes);
    return 0;
}
