#include "../../netload/net.h"

enum { CLIENTS = 16, KINDS = 4, MOST = 128 };

/* Whole replies, written out from RFC 1035 and RFC 3596. The identifier comes first. */
static const struct {
    const char *hex;
    int name;
} cases[KINDS] = {
    {"0000850000010001000000000562656e636804746573740000010001"
     "c00c000100010000003c0004c0000201",
     12},
    {"0000850000010001000000000562656e6368047465737400001c0001"
     "c00c001c00010000003c001020010db8000000000000000000000001",
     12},
    {"0000850000010001000000000562656e636804746573740000100001"
     "c00c001000010000003c000a0962656e63686d61726b",
     12},
    {"00008503000100000000000006616273656e7404746573740000010001", 13},
};

typedef struct {
    unsigned char ask[MOST], reply[MOST];
    size_t ask_len, reply_len;
} Exchange;

static Exchange exchanges[KINDS];
static int packets, window, ops;
static pthread_barrier_t ready, go;
static u64 digests[CLIENTS], sizes[CLIENTS];

static void prepare(void) {
    for (int k = 0; k < KINDS; ++k) {
        Exchange *x = &exchanges[k];
        x->reply_len = strlen(cases[k].hex) / 2;
        for (size_t i = 0; i < x->reply_len; ++i)
            CHECK(sscanf(cases[k].hex + 2 * i, "%2hhx", x->reply + i) == 1);
        x->ask_len = 12 + cases[k].name + 4;
        memcpy(x->ask, x->reply, x->ask_len);
        memcpy(x->ask, "\0\0\1\0\0\1\0\0\0\0\0\0", 12);
    }
}

/* Each answer over one stream, its length and body cut into single bytes. */
static void verify(int port) {
    int fd = dial(SOCK_STREAM, port);
    for (int k = 0; k < KINDS; ++k) {
        Exchange *x = &exchanges[k];
        unsigned char wire[MOST + 2] = {0, x->ask_len}, want[MOST + 2] = {0, x->reply_len};
        memcpy(wire + 2, x->ask, x->ask_len);
        memcpy(want + 2, x->reply, x->reply_len);
        for (size_t i = 0; i < x->ask_len + 2; ++i) send_all(fd, wire + i, 1);
        expect(fd, want, x->reply_len + 2);
    }
    close(fd);
}

static void *worker(void *arg) {
    int id = (long)arg, fd = dial(SOCK_DGRAM, packets);
    u64 h = 14695981039346656037ull;
    pthread_barrier_wait(&ready);
    pthread_barrier_wait(&go);
    for (int i = 0; i < ops; i += window) {
        for (int j = i; j < i + window; ++j) {
            Exchange *x = &exchanges[(j + id) % KINDS];
            unsigned char ask[MOST];
            memcpy(ask, x->ask, x->ask_len);
            ask[0] = (id * 4051 + j) >> 8;
            ask[1] = id * 4051 + j;
            CHECK(send(fd, ask, x->ask_len, 0) == (ssize_t)x->ask_len);
            sizes[id] += x->ask_len + x->reply_len;
        }
        for (int j = i; j < i + window; ++j) {
            Exchange *x = &exchanges[(j + id) % KINDS];
            unsigned char got[MOST + 1];
            CHECK(recv(fd, got, sizeof got, 0) == (ssize_t)x->reply_len);
            CHECK(got[0] == (unsigned char)((id * 4051 + j) >> 8) &&
                  got[1] == (unsigned char)(id * 4051 + j) &&
                  !memcmp(got + 2, x->reply + 2, x->reply_len - 2));
            h = fnv(h, got, x->reply_len);
        }
    }
    digests[id] = h;
    close(fd);
    return NULL;
}

static void stream_load(int port) {
    int fd = dial(SOCK_STREAM, port);
    u64 digest = 14695981039346656037ull, bytes = 0;
    for (int i = -KINDS; i < ops; ++i) {
        Exchange *x = &exchanges[(i + KINDS) % KINDS];
        unsigned char ask[MOST + 2] = {0, x->ask_len};
        unsigned char want[MOST + 2] = {0, x->reply_len}, got[MOST + 2];
        memcpy(ask + 2, x->ask, x->ask_len);
        memcpy(want + 2, x->reply, x->reply_len);
        ask[2] = want[2] = (uint16_t)i >> 8;
        ask[3] = want[3] = (uint16_t)i;
        if (!i) measure_start();
        send_all(fd, ask, x->ask_len + 2);
        size_t n = x->reply_len + 2;
        CHECK(recv(fd, got, n, MSG_WAITALL) == (ssize_t)n && !memcmp(got, want, n));
        if (i >= 0) {
            digest = fnv(digest, got, n);
            bytes += x->ask_len + x->reply_len + 4;
        }
    }
    measure_end(ops, bytes, digest);
    close(fd);
}

int main(int argc, char **argv) {
    CHECK(argc == 5);
    packets = atoi(argv[2]);
    window = atoi(argv[3]);
    ops = atoi(argv[4]);
    CHECK(ops > 0);
    load_begin();
    prepare();
    verify(atoi(argv[1]));
    if (!strcmp(argv[3], "tcp")) {
        stream_load(atoi(argv[1]));
        return 0;
    }
    CHECK(window > 0 && window <= 8 && ops % window == 0);
    pthread_t threads[CLIENTS];
    CHECK(!pthread_barrier_init(&ready, NULL, CLIENTS + 1));
    CHECK(!pthread_barrier_init(&go, NULL, CLIENTS + 1));
    for (long i = 0; i < CLIENTS; ++i) CHECK(!pthread_create(&threads[i], NULL, worker, (void *)i));
    pthread_barrier_wait(&ready);
    measure_start();
    pthread_barrier_wait(&go);
    u64 h = 14695981039346656037ull, bytes = 0;
    for (int i = 0; i < CLIENTS; ++i) {
        CHECK(!pthread_join(threads[i], NULL));
        h = fnv(h, &digests[i], sizeof digests[i]);
        bytes += sizes[i];
    }
    measure_end((u64)CLIENTS * ops, bytes, h);
    return 0;
}
