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
#include <inttypes.h>
#include <roaring/roaring.h>
#include <roaring/isadetection.h>

typedef roaring_bitmap_t *(*operation)(const roaring_bitmap_t *, const roaring_bitmap_t *);
static const char *names[] = {"and", "or", "xor", "diff"};
static const operation ops[] = {roaring_bitmap_and, roaring_bitmap_or,
                                roaring_bitmap_xor, roaring_bitmap_andnot};
typedef struct { uint32_t *v, n; } row;

static void require(int ok, const char *what) {
    if (!ok) { fprintf(stderr, "roaring: %s\n", what); exit(1); }
}

static void write_row(FILE *f, row x) {
    require(fwrite(&x.n, 4, 1, f) == 1 && fwrite(x.v, 4, x.n, f) == x.n, "write row");
}

static row csv(const char *path) {
    FILE *f = fopen(path, "r");
    require(f != NULL, path);
    row r = {0};
    uint32_t cap = 0, v;
    while (fscanf(f, "%" SCNu32, &v) == 1) {
        require(!r.n || v > r.v[r.n - 1], "unordered input");
        if (r.n == cap) {
            cap = cap ? cap * 2 : 256;
            r.v = realloc(r.v, sizeof(v) * cap);
            require(r.v != NULL, "allocation");
        }
        r.v[r.n++] = v;
        int c = fgetc(f);
        if (c == EOF) break;
        require(c == ',' || c == '\n' || c == '\r', "CSV delimiter");
    }
    require(feof(f) && fclose(f) == 0, "CSV input");
    return r;
}

// Merge original sorted integers without consulting either bitmap representation.
static void oracle(FILE *f, row a, row b, int op) {
    row r = {malloc((size_t)(a.n + b.n + 1) * 4), 0};
    require(r.v != NULL, "allocation");
    uint32_t i = 0, j = 0;
    while (i < a.n || j < b.n) {
        uint64_t x = i < a.n ? a.v[i] : UINT64_MAX;
        uint64_t y = j < b.n ? b.v[j] : UINT64_MAX;
        int keep = op == 0 ? x == y : op == 1 ? 1 : op == 2 ? x != y : x < y;
        if (keep) r.v[r.n++] = x < y ? x : y;
        i += x <= y;
        j += y <= x;
    }
    write_row(f, r);
    free(r.v);
}

static void prepare(char *prefix, int n, char **paths) {
    FILE *answers[4], *input = fopen(prefix, "wb");
    require(input && fwrite(&n, 4, 1, input) == 1, "input header");
    for (int op = 0; op < 4; ++op) {
        char path[4096];
        require(snprintf(path, sizeof(path), "%s.%s", prefix, names[op]) < 4096, "path");
        answers[op] = fopen(path, "wb");
        require(answers[op] != NULL, "oracle output");
    }
    row prev = {0};
    for (int i = 0; i < n; ++i) {
        row x = csv(paths[i]);
        write_row(input, x);
        if (i) for (int op = 0; op < 4; ++op) oracle(answers[op], prev, x, op);
        free(prev.v);
        prev = x;
    }
    free(prev.v);
    for (int op = 0; op < 4; ++op) require(!fclose(answers[op]), "close oracle");
    require(!fclose(input), "close input");
}

static row read_row(FILE *f) {
    row x;
    require(fread(&x.n, 4, 1, f) == 1, "row header");
    x.v = malloc(((size_t)x.n + 1) * 4);
    require(x.v && fread(x.v, 4, x.n, f) == x.n, "row data");
    return x;
}

// Each value once, in a fixed stride order.
static row probes(const roaring_bitmap_t *b) {
    row x = {NULL, (uint32_t)roaring_bitmap_get_cardinality(b)};
    uint32_t *v = malloc(((size_t)x.n + 1) * 4);
    x.v = malloc(((size_t)x.n + 1) * 4);
    require(v && x.v, "allocation");
    roaring_bitmap_to_uint32_array(b, v);
    for (uint64_t j = 0; j < x.n; ++j) x.v[j] = v[j * 2654435761u % x.n];
    free(v);
    return x;
}

static uint64_t now(void) {
    struct timespec t;
    require(!clock_gettime(CLOCK_MONOTONIC, &t), "clock");
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

int main(int argc, char **argv) {
    if (argc >= 5 && !strcmp(argv[1], "prepare")) {
        prepare(argv[2], argc - 3, argv + 3);
        return 0;
    }
    if (argc == 2 && !strcmp(argv[1], "isa")) {
        int f = croaring_hardware_support();
        puts((f & ROARING_SUPPORTS_AVX512) && CROARING_COMPILER_SUPPORTS_AVX512 ?
             "AVX512" : f & ROARING_SUPPORTS_AVX2 ? "AVX2" : "scalar");
        return 0;
    }
    require(argc == 4 || argc == 6, "input op passes [ctl ack]");
    int op = 0, lookup = !strcmp(argv[2], "contains");
    while (!lookup && op < 4 && strcmp(names[op], argv[2])) ++op;
    require(op < 4, "operation");
    int passes = atoi(argv[3]);
    require(passes > 0 && passes <= 1000000, "passes");
    FILE *input = fopen(argv[1], "rb");
    uint32_t n;
    require(input && fread(&n, 4, 1, input) == 1 && n >= 2, "input");
    roaring_bitmap_t **sets = calloc(n, sizeof(*sets));
    require(sets != NULL, "allocation");
    for (uint32_t i = 0; i < n; ++i) {
        row x = read_row(input);
        sets[i] = roaring_bitmap_of_ptr(x.n, x.v);
        require(sets[i] != NULL, "build");
        roaring_bitmap_run_optimize(sets[i]);
        free(x.v);
    }
    require(fgetc(input) == EOF && !fclose(input), "end of input");
    char path[4096];
    require(snprintf(path, sizeof(path), "%s.%s", argv[1], names[op]) < 4096, "path");
    FILE *answers = fopen(path, "rb");
    require(answers != NULL, "answers");
    operation apply = ops[op];
    uint64_t expected = 0, lookups = 0;
    row *rows = calloc(n, sizeof(*rows));
    require(rows != NULL, "allocation");
    for (uint32_t i = 1; i < n; ++i) {
        row want = read_row(answers);
        roaring_bitmap_t *r = apply(sets[i - 1], sets[i]);
        require(r && roaring_bitmap_get_cardinality(r) == want.n, "cardinality mismatch");
        uint32_t *got = malloc(((size_t)want.n + 1) * 4);
        require(got != NULL, "allocation");
        roaring_bitmap_to_uint32_array(r, got);
        require(!memcmp(want.v, got, want.n * 4ull), "value mismatch");
        expected += lookup ? want.n : want.n != 0;
        if (lookup) {
            rows[i] = probes(sets[i]);
            lookups += rows[i].n;
        }
        roaring_bitmap_free(r);
        free(got);
        free(want.v);
    }
    require(fgetc(answers) == EOF && !fclose(answers), "end of answers");
    int fifo = argc == 6 && perf_fifo_ready(argv[4], argv[5]);
    uint64_t live = 0;
    if (fifo) require(!perf_toggle(argv[4], argv[5], "enable\n"), "enable");
    uint64_t start = now();
    for (int pass = 0; pass < passes; ++pass) {
        for (uint32_t i = 1; i < n && lookup; ++i)
            for (uint32_t j = 0; j < rows[i].n; ++j)
                live += roaring_bitmap_contains(sets[i - 1], rows[i].v[j]);
        for (uint32_t i = 1; i < n && !lookup; ++i) {
            roaring_bitmap_t *r = apply(sets[i - 1], sets[i]);
            live += !roaring_bitmap_is_empty(r);
            roaring_bitmap_free(r);
        }
    }
    uint64_t ns = now() - start;
    if (fifo) require(!perf_toggle(argv[4], argv[5], "disable\n"), "disable");
    require(live == expected * passes, "iteration mismatch");
    if (lookup)
        printf("{\"lookups\":%" PRIu64 ",\"hits\":%" PRIu64 ",\"kernel_ns\":%" PRIu64 "}\n",
               lookups * passes, live, ns);
    else printf("{\"pairs\":%" PRIu64 ",\"nonempty\":%" PRIu64 ",\"kernel_ns\":%" PRIu64 "}\n",
           (uint64_t)(n - 1) * passes, live, ns);
    for (uint32_t i = 0; i < n; ++i) {
        roaring_bitmap_free(sets[i]);
        free(rows[i].v);
    }
    free(rows);
    free(sets);
}
