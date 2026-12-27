#include "../../netload/net.h"

enum { CLIENTS = 16, KINDS = 5, KEYS = 64 };

static int port, depth, ops;
static pthread_barrier_t ready, go;
static u64 digests[CLIENTS], sizes[CLIENTS];

static int open_client(void) {
    static const char hello[] = "*2\r\n$5\r\nHELLO\r\n$1\r\n3\r\n";
    static const char reply[] = "%2\r\n$6\r\nserver\r\n$6\r\nhirsel\r\n$5\r\nproto\r\n:3\r\n";
    int fd = dial(SOCK_STREAM, port);
    send_all(fd, hello, sizeof hello - 1);
    expect(fd, reply, sizeof reply - 1);
    return fd;
}

/* Values with NUL and CRLF, one byte at a time, across two connections and past 8 KiB. */
static void verify(void) {
    static const char set[] = "*3\r\n$3\r\nSET\r\n$1\r\nx\r\n$4\r\na\0\r\n\r\n";
    static const char query[] = "*4\r\n$4\r\nMGET\r\n$1\r\nx\r\n$1\r\ny\r\n$1\r\nx\r\n"
                                "*2\r\n$4\r\nINCR\r\n$1\r\nx\r\n";
    static const char reply[] = "*3\r\n$4\r\na\0\r\n\r\n_\r\n$4\r\na\0\r\n\r\n"
                                "-ERR value is not an integer or out of range\r\n";
    static const char get[] = "*2\r\n$3\r\nget\r\n$1\r\nx\r\n";
    static char wire[16640];
    int a = open_client(), b = open_client();
    for (size_t i = 0; i < sizeof set - 1; ++i) send_all(a, set + i, 1);
    expect(a, "+OK\r\n", 5);
    send_all(b, query, sizeof query - 1);
    expect(b, reply, sizeof reply - 1);
    for (int n = 0; n <= 16384; n = n ? 2 * n : 1) {
        int head = sprintf(wire, "*3\r\n$3\r\nSET\r\n$1\r\nx\r\n$%d\r\n", n);
        for (int i = 0; i < n; ++i) wire[head + i] = i * 73 + 19;
        memcpy(wire + head + n, "\r\n", 2);
        send_all(a, wire, head + n + 2);
        expect(a, "+OK\r\n", 5);
        send_all(b, get, sizeof get - 1);
        expect(b, wire + head - (n > 9999 ? 8 : n > 999 ? 7 : n > 99 ? 6 : n > 9 ? 5 : 4),
               n + 2 + (n > 9999 ? 8 : n > 999 ? 7 : n > 99 ? 6 : n > 9 ? 5 : 4));
    }
    close(a);
    close(b);
}

static int command(char *out, int kind, int id, int key) {
    switch (kind) {
    case 0: return sprintf(out, "*1\r\n$4\r\nPING\r\n");
    case 1: return sprintf(out, "*3\r\n$3\r\nSET\r\n$6\r\nk%02d:%02d\r\n$8\r\nvalue%03d\r\n", id, key, key);
    case 2: return sprintf(out, "*2\r\n$3\r\nGET\r\n$6\r\nk%02d:%02d\r\n", id, key);
    case 3: return sprintf(out, "*3\r\n$4\r\nMGET\r\n$6\r\nk%02d:%02d\r\n$4\r\nmiss\r\n", id, key);
    default: return sprintf(out, "*2\r\n$4\r\nINCR\r\n$3\r\nc%02d\r\n", id);
    }
}

static int answer(char *out, int kind, int key, int count) {
    switch (kind) {
    case 0: return sprintf(out, "+PONG\r\n");
    case 1: return sprintf(out, "+OK\r\n");
    case 2: return sprintf(out, "$8\r\nvalue%03d\r\n", key);
    case 3: return sprintf(out, "*2\r\n$8\r\nvalue%03d\r\n_\r\n", key);
    default: return sprintf(out, ":%d\r\n", count);
    }
}

static void *worker(void *arg) {
    int id = (long)arg, fd = open_client(), count = 0;
    u64 h = 14695981039346656037ull;
    char wire[4096], reply[4096];
    for (int key = 0; key < KEYS; ++key) {
        send_all(fd, wire, command(wire, 1, id, key));
        expect(fd, "+OK\r\n", 5);
    }
    pthread_barrier_wait(&ready);
    pthread_barrier_wait(&go);
    for (int i = 0; i < ops; i += depth) {
        int in = 0, out = 0;
        for (int j = i; j < i + depth; ++j) {
            int kind = j % KINDS, key = j / KINDS % KEYS;
            count += kind == 4;
            in += command(wire + in, kind, id, key);
            out += answer(reply + out, kind, key, count);
        }
        send_all(fd, wire, in);
        expect(fd, reply, out);
        h = fnv(h, reply, out);
        sizes[id] += in + out;
    }
    digests[id] = h;
    close(fd);
    return NULL;
}

int main(int argc, char **argv) {
    CHECK(argc == 4);
    port = atoi(argv[1]);
    depth = atoi(argv[2]);
    ops = atoi(argv[3]);
    CHECK(depth > 0 && depth <= 32 && ops > 0 && ops % depth == 0);
    load_begin();
    verify();
    pthread_t threads[CLIENTS];
    CHECK(!pthread_barrier_init(&ready, NULL, CLIENTS + 1));
    CHECK(!pthread_barrier_init(&go, NULL, CLIENTS + 1));
    for (long i = 0; i < CLIENTS; ++i) CHECK(!pthread_create(&threads[i], NULL, worker, (void *)i));
    pthread_barrier_wait(&ready);
    measure_start();
    pthread_barrier_wait(&go);
    u64 h = 0, bytes = 0;
    for (int i = 0; i < CLIENTS; ++i) {
        CHECK(!pthread_join(threads[i], NULL));
        h = fnv(h, &digests[i], sizeof digests[i]);
        bytes += sizes[i];
    }
    measure_end((u64)CLIENTS * ops, bytes, h);
    return 0;
}
