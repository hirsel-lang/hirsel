#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <semaphore.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

typedef uint32_t U32;
typedef uint64_t U64;
typedef unsigned char U8;

unsigned long crc32(unsigned long crc, const U8 *data, unsigned n);

enum { CORPUS = 65536, HEADER = 16, FRAME = HEADER + 1024, WRITERS = 64 };

typedef struct {
    U64 id;
    sem_t durable;
    size_t size;
    U8 frame[FRAME];
} Writer;

static U8 words[CORPUS];
static Writer writers[WRITERS];
static U64 count, groups;
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t full = PTHREAD_COND_INITIALIZER;
static U64 waiting;

static void die(const char *why) {
    fprintf(stderr, "%s\n", why);
    exit(1);
}

static U64 advance(U64 x) { return x * 6364136223846793005ULL + 1442695040888963407ULL; }

static U64 now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000000000ULL + t.tv_nsec;
}

static void corpus(void) {
    U64 x = 17;
    for (size_t i = 0; i < CORPUS; i += 8) {
        x = advance(x);
        U64 word = x ^ x >> 29;
        memcpy(words + i, &word, 8);
    }
}

static U64 cut(U64 writer, U64 seq, U64 *start) {
    U64 x = advance(advance(seq * 64 + writer)), size = 64 + (x >> 32) % 961;
    *start = (x >> 45) % (CORPUS - size);
    return size;
}

static void wait_for(sem_t *s) {
    while (sem_wait(s))
        if (errno != EINTR) die("sem_wait");
}

static void *writer(void *arg) {
    Writer *w = arg;
    for (U64 seq = 0; seq < groups; ++seq) {
        U64 start, size = cut(w->id, seq, &start);
        U32 head[4] = {size, 0, w->id, seq};
        memcpy(w->frame, head, HEADER);
        memcpy(w->frame + HEADER, words + start, size);
        U32 crc = crc32(0, w->frame + 8, HEADER - 8 + size);
        memcpy(w->frame + 4, &crc, 4);
        w->size = HEADER + size;
        pthread_mutex_lock(&lock);
        if (++waiting == count) pthread_cond_signal(&full);
        pthread_mutex_unlock(&lock);
        wait_for(&w->durable);
    }
    return NULL;
}

static void put(int log, const U8 *data, size_t n, U64 at) {
    while (n) {
        ssize_t done = pwrite(log, data, n, at);
        if (done < 0 && errno == EINTR) continue;
        if (done <= 0) die("pwrite");
        data += done, n -= done, at += done;
    }
}

static void commit(int log) {
    static U8 batch[WRITERS * FRAME];
    pthread_t threads[WRITERS];
    U64 at = 0;
    for (U64 i = 0; i < count; ++i) {
        writers[i].id = i;
        sem_init(&writers[i].durable, 0, 0);
        if (pthread_create(&threads[i], NULL, writer, &writers[i])) die("pthread_create");
    }
    for (U64 g = 0; g < groups; ++g) {
        size_t size = 0;
        pthread_mutex_lock(&lock);
        while (waiting < count) pthread_cond_wait(&full, &lock);
        waiting = 0;
        pthread_mutex_unlock(&lock);
        for (U64 i = 0; i < count; ++i) {
            memcpy(batch + size, writers[i].frame, writers[i].size);
            size += writers[i].size;
        }
        put(log, batch, size, at);
        if (fdatasync(log)) die("fdatasync");
        at += size;
        for (U64 i = 0; i < count; ++i) sem_post(&writers[i].durable);
    }
    for (U64 i = 0; i < count; ++i) pthread_join(threads[i], NULL);
}

static void recover(const U8 *log, U64 n) {
    U64 at = 0;
    for (U64 seq = 0; seq < groups; ++seq)
        for (U64 id = 0; id < count; ++id) {
            U32 head[4];
            if (n - at < HEADER) die("the log ends inside a header");
            memcpy(head, log + at, HEADER);
            if (n - at - HEADER < head[0]) die("the log ends inside a record");
            if (crc32(0, log + at + 8, HEADER - 8 + head[0]) != head[1]) die("a record has a wrong checksum");
            if (head[2] != id || head[3] != seq) die("a record is out of order");
            at += HEADER + head[0];
        }
    if (at != n) die("the log has bytes after its last record");
}

static void perf_toggle(const char *ctl, const char *ack, const char *command) {
    char got[5];
    int out = open(ctl, O_WRONLY), in = open(ack, O_RDONLY);
    ssize_t n = strlen(command);
    if (out < 0 || in < 0 || write(out, command, n) != n) die("perf.ctl");
    for (size_t at = 0; at < sizeof got; at += n)
        if ((n = read(in, got + at, sizeof got - at)) <= 0) die("perf.ack");
    if (memcmp(got, "ack\n", sizeof got)) die("perf did not acknowledge");
    close(out);
    close(in);
}

int main(int argc, char **argv) {
    if (argc != 5 && argc != 7) die("WRITERS GROUPS LOG check|time [CTL ACK]");
    count = strtoull(argv[1], NULL, 10);
    groups = strtoull(argv[2], NULL, 10);
    if (!count || count > WRITERS || !groups || groups > 1048576) die("WRITERS GROUPS");
    int log = open(argv[3], O_RDWR | O_CREAT | O_TRUNC, 0666);
    U64 total = 0, start;
    for (U64 seq = 0; seq < groups; ++seq)
        for (U64 id = 0; id < count; ++id) total += HEADER + cut(id, seq, &start);
    U8 *image = calloc(total, 1);
    if (log < 0 || !image) die("cannot create the log");
    put(log, image, total, 0);
    if (fdatasync(log)) die("fdatasync");
    corpus();
    if (argc == 7) perf_toggle(argv[5], argv[6], "enable\n");
    U64 begin = now();
    commit(log);
    U64 ns = now() - begin;
    if (argc == 7) perf_toggle(argv[5], argv[6], "disable\n");
    struct stat st;
    if (fstat(log, &st) || (U64)st.st_size != total) die("the log has a wrong size");
    for (U64 at = 0; at < total;) {
        ssize_t n = pread(log, image + at, total - at, at);
        if (n <= 0) die("pread");
        at += n;
    }
    recover(image, total);
    if (!strcmp(argv[4], "time")) unlink(argv[3]);
    else ns = 0;
    printf("{\"records\":%lu,\"commits\":%lu,\"bytes\":%lu,\"digest\":\"%08lx\",\"kernel_ns\":%lu}\n",
           count * groups, groups, total, crc32(crc32(0, NULL, 0), image, total), ns);
}
