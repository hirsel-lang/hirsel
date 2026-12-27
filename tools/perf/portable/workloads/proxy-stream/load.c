#include "../../netload/net.h"
#include <semaphore.h>

enum { CLIENTS = 64, CHUNK = 16384, MOST = 1048576, PORTS = 65536 };

static char body[MOST];
static int port, size, requests;
static pthread_barrier_t ready, go;
static sem_t seen;
static u64 digests[CLIENTS];
static char upstream[PORTS];

static u64 words(u64 h, const char *data, size_t n) {
    for (size_t i = 0; i < n; i += 8) {
        u64 v;
        memcpy(&v, data + i, 8);
        h = (h ^ v) * 1099511628211ull;
        h ^= h >> 29;
    }
    return h;
}

/* A connection's unread bytes. */
typedef struct {
    int fd;
    size_t at, len;
    char data[65536];
} Input;

static void fill(Input *in) {
    if (in->at == in->len) in->at = in->len = 0;
    if (in->len == sizeof in->data) {
        memmove(in->data, in->data + in->at, in->len -= in->at);
        in->at = 0;
    }
    ssize_t n = recv(in->fd, in->data + in->len, sizeof in->data - in->len, 0);
    CHECK(n > 0);
    in->len += n;
}

static void line(Input *in, char *out, size_t room) {
    size_t n = 0;
    for (;;) {
        if (in->at == in->len) fill(in);
        CHECK(n + 1 < room);
        out[n++] = in->data[in->at++];
        if (n >= 2 && out[n - 2] == '\r' && out[n - 1] == '\n') break;
    }
    out[n - 2] = 0;
}

static void copy(Input *in, char *out, size_t n) {
    while (n) {
        if (in->at == in->len) fill(in);
        size_t part = in->len - in->at < n ? in->len - in->at : n;
        memcpy(out, in->data + in->at, part);
        in->at += part;
        out += part;
        n -= part;
    }
}

/* The origin: one thread for each connection the proxy opens. A probe's second chunk waits until
 * the client has part of the first, which a proxy that collects whole replies never reaches. */
static void *serve(void *arg) {
    int fd = (long)arg;
    char text[1024], head[256];
    size_t n = 0;
    for (;;) {
        ssize_t got = recv(fd, text + n, sizeof text - 1 - n, 0);
        if (got <= 0) break;
        text[n += got] = 0;
        if (n < 4 || memcmp(text + n - 4, "\r\n\r\n", 4)) continue;
        int probe = !strncmp(text, "GET /bytes/probe HTTP/1.1\r\n", 27), want = 4 * CHUNK, end = 0;
        if (!probe) CHECK(sscanf(text, "GET /bytes/%d HTTP/1.1\r\n%n", &want, &end) == 1 && end);
        CHECK(want > 0 && want <= MOST && want % CHUNK == 0);
        CHECK(!strcasestr(text, "\r\nX-Hop:") && !strcasestr(text, "\r\nConnection: X-Hop"));
        struct sockaddr_in from;
        socklen_t size = sizeof from;
        CHECK(!getpeername(fd, (void *)&from, &size));
        send_all(fd, head,
                 sprintf(head,
                         "HTTP/1.1 200 OK\r\nX-Origin-Port: %d\r\nX-Hop: 1\r\nConnection: X-Hop\r\n"
                         "Transfer-Encoding: chunked\r\n\r\n",
                         ntohs(from.sin_port)));
        for (int at = 0; at < want; at += CHUNK) {
            char part[CHUNK + 16];
            if (probe && at == CHUNK) CHECK(!sem_wait(&seen));
            int k = sprintf(part, "%x\r\n", CHUNK);
            memcpy(part + k, body + at, CHUNK);
            memcpy(part + k + CHUNK, "\r\n", 2);
            send_all(fd, part, k + CHUNK + 2);
        }
        send_all(fd, "0\r\n\r\n", 5);
        n = 0;
    }
    close(fd);
    return NULL;
}

static void *origin(void *arg) {
    for (;;) {
        pthread_t thread;
        long fd = accept4((long)arg, NULL, NULL, SOCK_CLOEXEC);
        CHECK(fd >= 0);
        nodelay(fd);
        CHECK(!pthread_create(&thread, NULL, serve, (void *)fd) && !pthread_detach(thread));
    }
}

static u64 fetch(Input *in, char *into, int probe) {
    char ask[256], text[1024];
    int want = probe ? 4 * CHUNK : size, from = 0, chunked = 0, got = 0, n;
    n = probe ? sprintf(ask, "GET /bytes/probe HTTP/1.1\r\n")
              : sprintf(ask, "GET /bytes/%d HTTP/1.1\r\n", size);
    n += sprintf(ask + n, "Host: 127.0.0.1:%d\r\nX-Hop: 1\r\nConnection: X-Hop\r\n\r\n", port);
    send_all(in->fd, ask, n);
    line(in, text, sizeof text);
    CHECK(!strncmp(text, "HTTP/1.1 200 ", 13));
    for (;;) {
        line(in, text, sizeof text);
        if (!*text) break;
        CHECK(strncasecmp(text, "X-Hop:", 6) && strcasecmp(text, "Connection: close"));
        chunked += !strcasecmp(text, "Transfer-Encoding: chunked");
        if (!strncasecmp(text, "X-Origin-Port: ", 15)) from = atoi(text + 15);
    }
    CHECK(chunked == 1 && from > 0 && from < PORTS);
    __atomic_store_n(&upstream[from], 1, __ATOMIC_RELAXED);
    for (;;) {
        char *end;
        line(in, text, sizeof text);
        unsigned long part = strtoul(text, &end, 16);
        CHECK(end != text && (!*end || *end == ';'));
        if (!part) break;
        CHECK(part <= (unsigned long)(want - got));
        if (probe && !got) {
            copy(in, into, 1);
            CHECK(!sem_post(&seen));
            copy(in, into + 1, part - 1);
        } else {
            copy(in, into + got, part);
        }
        got += part;
        copy(in, text, 2);
        CHECK(!memcmp(text, "\r\n", 2));
    }
    line(in, text, sizeof text);
    CHECK(!*text && got == want && !memcmp(into, body, want));
    return words(14695981039346656037ull, into, want);
}

static void *worker(void *arg) {
    int id = (long)arg;
    Input *in = calloc(1, sizeof *in);
    char *into = malloc(MOST);
    CHECK(in && into);
    in->fd = dial(SOCK_STREAM, port);
    fetch(in, into, 0);
    pthread_barrier_wait(&ready);
    pthread_barrier_wait(&go);
    u64 h = 14695981039346656037ull;
    for (int i = 0; i < requests; ++i) {
        u64 one = fetch(in, into, 0);
        h = fnv(h, &one, sizeof one);
    }
    digests[id] = h;
    close(in->fd);
    free(in);
    free(into);
    return NULL;
}

int main(int argc, char **argv) {
    CHECK(argc == 4);
    port = atoi(argv[1]);
    size = atoi(argv[2]);
    requests = atoi(argv[3]);
    CHECK(size > 0 && size <= MOST && size % CHUNK == 0 && requests > 0);
    load_begin();
    for (unsigned i = 0; i < MOST; ++i) body[i] = i * 37 + (i >> 10) + (i >> 17) * 13;
    int listener;
    pthread_t threads[CLIENTS], source;
    CHECK(!sem_init(&seen, 0, 0));
    printf("%d\n", bound(SOCK_STREAM, 0, &listener));
    CHECK(!fflush(stdout));
    CHECK(!pthread_create(&source, NULL, origin, (void *)(long)listener));
    Input *first = calloc(1, sizeof *first);
    char *into = malloc(MOST);
    CHECK(first && into);
    first->fd = dial(SOCK_STREAM, port);
    fetch(first, into, 1);
    close(first->fd);
    memset(upstream, 0, sizeof upstream);
    CHECK(!pthread_barrier_init(&ready, NULL, CLIENTS + 1));
    CHECK(!pthread_barrier_init(&go, NULL, CLIENTS + 1));
    for (long i = 0; i < CLIENTS; ++i) CHECK(!pthread_create(&threads[i], NULL, worker, (void *)i));
    pthread_barrier_wait(&ready);
    measure_start();
    pthread_barrier_wait(&go);
    u64 h = 14695981039346656037ull;
    int sockets = 0;
    for (int i = 0; i < CLIENTS; ++i) {
        CHECK(!pthread_join(threads[i], NULL));
        h = fnv(h, &digests[i], sizeof digests[i]);
    }
    for (int i = 0; i < PORTS; ++i) sockets += upstream[i];
    CHECK(sockets > 0 && sockets <= CLIENTS);
    u64 ops = (u64)CLIENTS * requests;
    measure_end(ops, ops * size, h);
    return 0;
}
