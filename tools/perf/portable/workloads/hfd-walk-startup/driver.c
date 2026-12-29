#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <openssl/sha.h>
#include <spawn.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define COUNT(a) (sizeof(a) / sizeof((a)[0]))
#define MAX_OUTPUT (4 * 1024 * 1024)

typedef struct {
    const char *name;
    int status;
    char *args[9];
} Query;

static const Query queries[] = {
    {"startup", 0, {"-t", "f", ".", "small"}},
    {"full", 0, {"-t", "f", "-H", "-I", ".", "walk"}},
    {"visible", 0, {"-t", "f", ".", "walk"}},
    {"extension", 0, {"-t", "f", "-e", "hirsel", ".", "walk"}},
    {"glob", 0, {"-t", "f", "-g", "*.json", "walk"}},
    {"depth", 0, {"-t", "f", "-d", "3", ".", "walk"}},
    {"substring", 0, {"-t", "f", "unit", "walk"}},
    {"regex", 0, {"-t", "f", "^unit_[0-9]+[.](json|hirsel)$", "walk"}},
    {"hidden", 0, {"-t", "f", "-H", ".", "walk"}},
    {"no-ignore", 0, {"-t", "f", "-I", ".", "walk"}},
    {"directories", 0, {"-t", "d", ".", "walk"}},
    {"all-directories", 0, {"-t", "d", "-H", "-I", ".", "walk"}},
    {"small-all", 0, {"-t", "f", "-H", "-I", ".", "small"}},
    {"small-dirs", 0, {"-t", "d", "-H", "-I", ".", "small"}},
    {"no-match", 0, {"-t", "f", "no_such_unit", "walk"}},
    {"invalid-flag", 2, {"--invalid-flag"}},
    {"missing-path", 1, {"-t", "f", ".", "does-not-exist"}},
};

static void fail(const char *what) {
    perror(what);
    exit(1);
}

static void require(bool ok, const char *why) {
    if (!ok) {
        fprintf(stderr, "%s\n", why);
        exit(1);
    }
}

static uint64_t splitmix(void) {
    static uint64_t state = 0x48464431;
    uint64_t z = (state += UINT64_C(0x9e3779b97f4a7c15));
    z = (z ^ (z >> 30)) * UINT64_C(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)) * UINT64_C(0x94d049bb133111eb);
    return z ^ (z >> 31);
}

static void write_file(const char *dir, const char *name, const char *text) {
    char *path;
    if (asprintf(&path, "%s/%s", dir, name) < 0) fail("asprintf");
    FILE *f = fopen(path, "wx");
    if (!f || fputs(text, f) < 0 || fclose(f)) fail(path);
    free(path);
}

static void tree(const char *root, bool small) {
    static const char *extensions[] = {
        "hirsel", "json", "c", "rs", "log", "md", "h", "txt", "toml", "js", "csv", "html"
    };
    if (mkdir(root, 0755)) fail(root);
    write_file(root, ".gitignore", "build/\nvendor/\n*.log\n");
    for (int branch = 0; branch < (small ? 8 : 128); ++branch) {
        char dir[256];
        strcpy(dir, root);
        for (int level = 1; level <= (small ? 1 : 8); ++level) {
            char part[32];
            if (level == 1 && branch < 2) {
                strcpy(part, branch == 0 ? "/build" : "/vendor");
            } else {
                snprintf(part, sizeof(part), "/%sdir%03d_%04x",
                         branch % 19 == 3 && level == 1 ? "." : "", branch,
                         (unsigned)(splitmix() & 65535));
            }
            strcat(dir, part);
            if (mkdir(dir, 0755)) fail(dir);
            int files = (small ? 8 : 16) - (branch == 0 && level == 1);
            if (!small && branch % 4 == 2 && (level == 2 || level == 5)) {
                write_file(dir, ".gitignore", level == 2 ? "*.csv\n!unit_*.log\n" : "!source_*.csv\n*.txt\n");
                --files;
            }
            unsigned offset = splitmix() % COUNT(extensions);
            for (int i = 0; i < files; ++i) {
                char name[64];
                unsigned id = (unsigned)(splitmix() % 1000000) * 16 + i;
                snprintf(name, sizeof(name), "%s%s_%u.%s", i == 0 ? "." : "",
                         splitmix() % 3 == 0 ? "unit" : "source", id,
                         extensions[(i + offset) % COUNT(extensions)]);
                write_file(dir, name, "");
            }
        }
    }
}

static void generate(void) {
    tree("small", true);
    tree("walk", false);
    FILE *f = fopen("queries.manifest", "w");
    if (!f) fail("queries.manifest");
    for (size_t i = 0; i < COUNT(queries); ++i) {
        const Query *q = &queries[i];
        fprintf(f, "%s\t%d", q->name, q->status);
        for (size_t j = 0; q->args[j]; ++j) fprintf(f, "\t%s", q->args[j]);
        fputc('\n', f);
    }
    if (fclose(f)) fail("queries.manifest");
}

static uint64_t now(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t)) fail("clock_gettime");
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

typedef struct {
    size_t bytes;
    uint64_t cold_start_ns, elapsed_ns;
} Launch;

static void spawn_ok(int rc) {
    if (rc) {
        errno = rc;
        fail("posix_spawn");
    }
}

static Launch launch(const Query *q, bool peer, char *out, size_t capacity) {
    char *args[20], *env[] = {"LC_ALL=C", "HOME=/nonexistent", "XDG_CONFIG_HOME=/nonexistent", NULL};
    size_t n = 0;
    args[n++] = peer ? "../fd" : "../hfd";
    if (peer) {
        args[n++] = "--color=never";
        args[n++] = "--threads=1";
        args[n++] = "--no-require-git";
        args[n++] = "--no-ignore-parent";
    } else {
        args[n++] = "-j";
        args[n++] = "1";
    }
    for (size_t j = 0; q->args[j]; ++j) args[n++] = q->args[j];
    args[n] = NULL;

    int p[2];
    if (pipe2(p, O_CLOEXEC)) fail("pipe");
    posix_spawn_file_actions_t actions;
    spawn_ok(posix_spawn_file_actions_init(&actions));
    spawn_ok(posix_spawn_file_actions_adddup2(&actions, p[1], STDOUT_FILENO));
    if (q->status)
        spawn_ok(posix_spawn_file_actions_addopen(&actions, STDERR_FILENO, "/dev/null", O_WRONLY, 0));
    pid_t pid;
    Launch r = {0};
    uint64_t start = now();
    spawn_ok(posix_spawn(&pid, args[0], &actions, NULL, args, env));
    close(p[1]);
    for (;;) {
        require(r.bytes < capacity, "stdout exceeds bound");
        ssize_t got = read(p[0], out + r.bytes, r.bytes ? capacity - r.bytes : 1);
        if (got < 0 && errno == EINTR) continue;
        if (got < 0) fail("read stdout");
        if (!got) break;
        if (!r.bytes) r.cold_start_ns = now() - start;
        r.bytes += (size_t)got;
    }
    int status;
    while (waitpid(pid, &status, 0) < 0)
        if (errno != EINTR) fail("waitpid");
    r.elapsed_ns = now() - start;
    close(p[0]);
    posix_spawn_file_actions_destroy(&actions);
    if (!WIFEXITED(status) || WEXITSTATUS(status) != q->status) {
        fprintf(stderr, "%s %s: exit %d (raw %d), expected %d\n", args[0], q->name,
                WIFEXITED(status) ? WEXITSTATUS(status) : -1, status, q->status);
        exit(1);
    }
    require(!q->status || !r.bytes, "error wrote to stdout");
    return r;
}

typedef struct {
    char *text;
    size_t size, count;
    char sha[65];
} Answer;

static void *allocate(size_t bytes) {
    void *p = malloc(bytes);
    if (!p) fail("malloc");
    return p;
}

static int line_cmp(const void *a, const void *b) {
    return strcmp(*(char *const *)a, *(char *const *)b);
}

static Answer canonical(const Query *q, char *out, size_t size) {
    bool dirs = q->args[1] && !strcmp(q->args[1], "d");
    Answer a = {.text = allocate(size + 1)};
    char **lines = allocate(16384 * sizeof(*lines));
    size_t start = 0;
    for (size_t j = 0; j < size; ++j) {
        require(out[j] != '\0', "NUL in path");
        if (out[j] != '\n') continue;
        size_t end = j;
        if (dirs && end > start && out[end - 1] == '/') --end;
        require(end > start && a.count < 16384, "empty path or extra output");
        out[end] = '\0';
        lines[a.count++] = out + start;
        start = j + 1;
    }
    require(start == size, "missing final newline");
    qsort(lines, a.count, sizeof(*lines), line_cmp);
    for (size_t i = 0; i < a.count; ++i) {
        require(!i || strcmp(lines[i - 1], lines[i]), "duplicate path");
        size_t len = strlen(lines[i]);
        memcpy(a.text + a.size, lines[i], len);
        a.size += len;
        a.text[a.size++] = '\n';
    }
    free(lines);
    a.text[a.size] = '\0';
    unsigned char hash[SHA256_DIGEST_LENGTH];
    require(SHA256((unsigned char *)a.text, a.size, hash) != NULL, "SHA256");
    for (size_t j = 0; j < sizeof(hash); ++j) sprintf(a.sha + 2 * j, "%02x", hash[j]);
    return a;
}

static void compare(const Query *q, Answer a, Answer b) {
    if (a.size == b.size && !memcmp(a.text, b.text, a.size)) return;
    size_t k = 0;
    while (k < a.size && k < b.size && a.text[k] == b.text[k]) ++k;
    while (k && a.text[k - 1] != '\n') --k;
    fprintf(stderr, "%s: %zu vs %zu paths, first difference at %zu\n%.160s\nvs\n%.160s\n",
            q->name, a.count, b.count, k, a.text + k, b.text + k);
    exit(1);
}

static Answer capture(const Query *q, bool peer) {
    char *buf = allocate(MAX_OUTPUT);
    Launch r = launch(q, peer, buf, MAX_OUTPUT);
    Answer a = canonical(q, buf, r.bytes);
    free(buf);
    return a;
}

static void oracle(void) {
    for (size_t i = 0; i < COUNT(queries); ++i) {
        const Query *q = &queries[i];
        Answer a = capture(q, false), b = capture(q, true);
        compare(q, a, b);
        printf("%s exit=%d paths=%zu bytes=%zu sha256=%s\n",
               q->name, q->status, a.count, a.size, a.sha);
        free(a.text);
        free(b.text);
    }
}

static void perf_toggle(int control, int ack, const char *cmd) {
    if (control < 0) return;
    if (write(control, cmd, strlen(cmd)) != (ssize_t)strlen(cmd)) fail("perf control");
    char buf[5];
    size_t read_bytes = 0;
    while (read_bytes < sizeof(buf)) {
        ssize_t n = read(ack, buf + read_bytes, sizeof(buf) - read_bytes);
        if (n < 0 && errno == EINTR) continue;
        require(n > 0, "missing perf acknowledgement");
        read_bytes += (size_t)n;
    }
    require(!memcmp(buf, "ack\n", 4), "invalid perf acknowledgement");
}

static int time_cmp(const void *a, const void *b) {
    uint64_t x = *(const uint64_t *)a, y = *(const uint64_t *)b;
    return (x > y) - (x < y);
}

typedef struct {
    bool peer;
    Answer expected;
    char *data;
    Launch *results;
} Engine;

static void report(const Query *q, Engine e, size_t runs) {
    uint64_t *cold = allocate(runs * sizeof(*cold));
    uint64_t *elapsed = allocate(runs * sizeof(*elapsed));
    for (size_t i = 0; i < runs; ++i) {
        Launch r = e.results[i];
        Answer a = canonical(q, e.data + i * (e.expected.size + 1), r.bytes);
        compare(q, e.expected, a);
        free(a.text);
        cold[i] = r.cold_start_ns;
        elapsed[i] = r.elapsed_ns;
    }
    qsort(cold, runs, sizeof(*cold), time_cmp);
    qsort(elapsed, runs, sizeof(*elapsed), time_cmp);
    size_t p95 = (runs * 95 + 99) / 100 - 1;
    printf("{\"case\":\"%s\",\"engine\":\"%s\",\"units\":%zu,"
           "\"paths\":%zu,\"out_sha256\":\"%s\","
           "\"cold_start_median_ns\":%" PRIu64 ",\"cold_start_p95_ns\":%" PRIu64 ","
           "\"elapsed_median_ns\":%" PRIu64 ",\"elapsed_p95_ns\":%" PRIu64 "}\n",
           q->name, e.peer ? "fd" : "hfd", runs, e.expected.count, e.expected.sha,
           cold[runs / 2], cold[p95], elapsed[runs / 2], elapsed[p95]);
    free(cold);
    free(elapsed);
    free(e.results);
    free(e.data);
    free(e.expected.text);
}

static void benchmark(const Query *q, const char *mode, int control, int ack) {
    size_t runs = !strcmp(q->name, "startup") ? 501 : 21;
    size_t count = !strcmp(mode, "ab") ? 2 : 1;
    Engine engines[2] = {{.peer = !strcmp(mode, "fd")}, {.peer = true}};
    for (size_t j = 0; j < count; ++j) {
        Engine *e = &engines[j];
        e->expected = capture(q, e->peer);
        require(e->expected.size > 0, "empty timed output");
        if (j) compare(q, engines[0].expected, e->expected);
        e->results = allocate(runs * sizeof(Launch));
        size_t bytes = runs * (e->expected.size + 1);
        e->data = allocate(bytes);
        memset(e->data, 0, bytes);
    }
    perf_toggle(control, ack, "enable\n");
    for (size_t i = 0; i < runs; ++i) {
        for (size_t j = 0; j < count; ++j) {
            Engine *e = &engines[j];
            size_t stride = e->expected.size + 1;
            e->results[i] = launch(q, e->peer, e->data + i * stride, stride);
        }
    }
    perf_toggle(control, ack, "disable\n");
    for (size_t j = 0; j < count; ++j) report(q, engines[j], runs);
}

int main(int argc, char **argv) {
    if (argc == 2 && !strcmp(argv[1], "generate")) {
        generate();
        return 0;
    }
    if (argc == 2 && !strcmp(argv[1], "oracle")) {
        if (chdir(".hfd-fixtures")) fail("chdir");
        oracle();
        return 0;
    }
    if ((argc == 5 || (argc == 8 && !strcmp(argv[5], "--perf-fifo"))) &&
        !strcmp(argv[1], "bench") &&
        (!strcmp(argv[3], "hfd") || !strcmp(argv[3], "fd") || !strcmp(argv[3], "ab"))) {
        int control = -1, ack = -1;
        if (argc == 8 && access(argv[6], F_OK) == 0) {
            control = open(argv[6], O_WRONLY | O_CLOEXEC);
            ack = open(argv[7], O_RDONLY | O_CLOEXEC);
            if (control < 0 || ack < 0) fail("perf FIFOs");
        }
        if (chdir(argv[2]) || chdir(".hfd-fixtures")) fail("chdir");
        for (size_t i = 0; i < COUNT(queries); ++i) {
            const Query *q = &queries[i];
            if (strcmp(q->name, argv[4]) || q->status || strcmp(q->args[1], "f")) continue;
            benchmark(q, argv[3], control, ack);
            return 0;
        }
    }
    fprintf(stderr, "driver generate | oracle | bench SETUP hfd|fd|ab CASE [--perf-fifo CTL ACK]\n");
    return 2;
}
