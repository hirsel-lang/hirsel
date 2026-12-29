#include "sqlite3.h"
#include <inttypes.h>
#include <openssl/sha.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static sqlite3 *db;

static void fail(const char *what) {
    fprintf(stderr, "%s: %s\n", what, db ? sqlite3_errmsg(db) : "setup");
    exit(1);
}

static void check(int rc) {
    if (rc != SQLITE_OK) fail(sqlite3_errstr(rc));
}

typedef struct {
    char *name, *sql, *text;
    int64_t keys[64];
    size_t count;
} Query;

static Query parse(char *line) {
    Query q = {0};
    q.name = strtok(line, "\t\n");
    q.sql = strtok(NULL, "\t\n");
    if (!q.name || !q.sql) fail("schedule");
    if (!strncmp(q.name, "bad-", 4)) return q;
    q.text = strtok(NULL, "\t\n");
    if (!q.text) fail("missing text");
    for (char *key; (key = strtok(NULL, ",\n"));) {
        char *end;
        int64_t n = strtoll(key, &end, 10);
        if (*end || q.count == 64) fail("invalid key");
        q.keys[q.count++] = n;
    }
    if (!q.count) fail("missing keys");
    return q;
}

static sqlite3_stmt *prepare(const Query *q) {
    sqlite3_stmt *s;
    check(sqlite3_prepare_v2(db, q->sql, -1, &s, NULL));
    if (!s) fail("empty SQL");
    return s;
}

static unsigned char data[1024 * 1024];
static size_t used;

static void put(const void *src, size_t size) {
    if (size > sizeof data - used) fail("output overflow");
    if (size) memcpy(data + used, src, size);
    used += size;
}

static void byte(unsigned char x) {
    put(&x, 1);
}

static void extract(sqlite3_stmt *s, int width) {
    byte(0);
    for (int i = 0; i < width; ++i) {
        int type = sqlite3_column_type(s, i);
        byte(type);
        switch (type) {
        case SQLITE_INTEGER: {
            int64_t x = sqlite3_column_int64(s, i);
            put(&x, 8);
            break;
        }
        case SQLITE_FLOAT: {
            double x = sqlite3_column_double(s, i);
            put(&x, 8);
            break;
        }
        case SQLITE_BLOB:
        case SQLITE_TEXT: {
            const void *p = type == SQLITE_BLOB ? sqlite3_column_blob(s, i) : sqlite3_column_text(s, i);
            uint64_t n = sqlite3_column_bytes(s, i);
            put(&n, 8);
            put(p, n);
            break;
        }
        case SQLITE_NULL: break;
        default: fail("storage class");
        }
    }
}

static uint64_t batch(const Query *q, sqlite3_stmt *reuse, int columns) {
    uint64_t rows = 0;
    if (columns) used = 0;
    for (size_t j = 0; j < q->count; ++j) {
        sqlite3_stmt *s = reuse ? reuse : prepare(q);
        check(sqlite3_bind_int64(s, 1, q->keys[j]));
        if (strcmp(q->text, "-")) check(sqlite3_bind_text(s, 2, q->text, -1, SQLITE_TRANSIENT));
        int width = columns ? sqlite3_column_count(s) : 0;
        if (columns) {
            byte(255);
            put(&width, 4);
        }
        int rc;
        while ((rc = sqlite3_step(s)) == SQLITE_ROW) {
            if (columns) extract(s, width);
            ++rows;
        }
        if (rc != SQLITE_DONE) fail("step");
        check(reuse ? sqlite3_reset(s) : sqlite3_finalize(s));
    }
    return rows;
}

static void digest(char hex[65]) {
    unsigned char hash[32];
    if (!SHA256(data, used, hash)) fail("SHA256");
    for (int i = 0; i < 32; ++i) sprintf(hex + i * 2, "%02x", hash[i]);
}

static void verify(const Query *q) {
    if (!q->count) {
        sqlite3_stmt *invalid = NULL;
        if (sqlite3_prepare_v2(db, q->sql, -1, &invalid, NULL) != SQLITE_ERROR || invalid)
            fail("expected prepare failure");
        printf("%s rejected\n", q->name);
        return;
    }
    char fresh[65], reused[65];
    sqlite3_stmt *s = prepare(q);
    uint64_t rows = batch(q, NULL, 1);
    digest(fresh);
    if (batch(q, s, 1) != rows) fail("reset changed row count");
    digest(reused);
    if (strcmp(fresh, reused)) fail("reset changed results");
    printf("%s %zu %" PRIu64 " %s\n", q->name, q->count, rows, fresh);
    check(sqlite3_finalize(s));
}

static uint64_t now(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t)) fail("clock");
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

static void control(const char *cmd) {
    if (access("perf.ctl", F_OK)) return;
    FILE *f = fopen("perf.ctl", "w");
    if (!f || fputs(cmd, f) < 0 || fclose(f)) fail("perf.ctl");
    f = fopen("perf.ack", "r");
    char ack[5];
    if (!f || fread(ack, 1, 5, f) != 5 || memcmp(ack, "ack\n", 5) || fclose(f)) fail("perf.ack");
}

static void measure(const Query *q, int fresh, uint64_t rounds) {
    if (!q->count || !rounds) fail("invalid run");
    sqlite3_stmt *s = prepare(q);
    uint64_t rows = 0, warm = batch(q, s, 1);
    control("enable\n");
    uint64_t start = now();
    for (uint64_t i = 0; i < rounds; ++i) rows += batch(q, fresh ? NULL : s, fresh);
    uint64_t ns = now() - start;
    control("disable\n");
    if (rows != warm * rounds || (!fresh && batch(q, s, 1) != warm)) fail("row count changed");
    char hex[65];
    digest(hex);
    printf("{\"calls\":%" PRIu64 ",\"rows\":%" PRIu64 ",\"digest\":\"%s\",\"kernel_ns\":%" PRIu64 "}\n",
           rounds * q->count, rows, hex, ns);
    check(sqlite3_finalize(s));
}

int main(int argc, char **argv) {
    int checking = argc == 3 && !strcmp(argv[1], "check");
    if (!checking && (argc != 6 || (strcmp(argv[1], "prepare") && strcmp(argv[1], "reuse"))))
        fail("expected check DIR or prepare|reuse DIR NAME ROUNDS WORK");
    if (chdir(argv[2])) fail("setup directory");
    FILE *fixture = fopen("fixture.db", "rb");
    if (!fixture) fail("fixture.db");
    while (fread(data, 1, sizeof data, fixture)) {}
    if (ferror(fixture) || fclose(fixture)) fail("preload");
    check(sqlite3_open_v2("fixture.db", &db, SQLITE_OPEN_READONLY, NULL));
    check(sqlite3_exec(db, "PRAGMA cache_size=4096; PRAGMA mmap_size=0; BEGIN", NULL, NULL, NULL));
    FILE *f = fopen("schedule.tsv", "r");
    if (!f || (!checking && chdir(argv[5]))) fail("schedule or work directory");
    char line[2048];
    int found = 0;
    while (fgets(line, sizeof line, f)) {
        Query q = parse(line);
        if (checking) verify(&q);
        else if (!strcmp(q.name, argv[3])) {
            measure(&q, !strcmp(argv[1], "prepare"), strtoull(argv[4], NULL, 10));
            found = 1;
            break;
        }
    }
    if (ferror(f) || (!checking && !found)) fail("missing query");
    fclose(f);
    check(sqlite3_close(db));
    return 0;
}
