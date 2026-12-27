#include "../../netload/net.h"
#include <strings.h>

enum { FIELDS = 256, FLUSH = 65536, SLOTS = 65536 };

typedef struct {
    char *data;
    size_t len, cap;
} Buf;

typedef struct {
    int fd, resp3;
    Buf in, out;
} Conn;

typedef struct Entry {
    struct Entry *next;
    char *key, *value;
    size_t key_len, value_len, value_cap;
    u64 hash;
} Entry;

typedef struct {
    const char *at;
    size_t len;
} Span;

static Entry *table[SLOTS];

static void add(Buf *b, const void *data, size_t n) {
    if (b->len + n > b->cap) {
        b->cap = 2 * (b->len + n);
        CHECK((b->data = realloc(b->data, b->cap)));
    }
    memcpy(b->data + b->len, data, n);
    b->len += n;
}

static void text(Buf *b, const char *s) {
    add(b, s, strlen(s));
}

static Entry **slot(Span key, u64 *hash) {
    *hash = fnv(14695981039346656037ull, key.at, key.len);
    Entry **e = &table[*hash % SLOTS];
    while (*e && ((*e)->hash != *hash || (*e)->key_len != key.len || memcmp((*e)->key, key.at, key.len)))
        e = &(*e)->next;
    return e;
}

static void put(Span key, const char *value, size_t n) {
    u64 hash;
    Entry **at = slot(key, &hash), *e = *at;
    if (!e) {
        CHECK((e = *at = calloc(1, sizeof *e)) && (e->key = malloc(key.len + 1)));
        memcpy(e->key, key.at, key.len);
        e->key_len = key.len;
        e->hash = hash;
    }
    if (n > e->value_cap || !e->value) {
        e->value_cap = n + 16;
        CHECK((e->value = realloc(e->value, e->value_cap)));
    }
    memcpy(e->value, value, n);
    e->value_len = n;
}

/* 1 and the advanced position, 0 when more input is needed, -1 when malformed. */
static int number(const Buf *b, size_t *pos, char marker, size_t *n) {
    size_t p = *pos;
    if (p == b->len) return 0;
    if (b->data[p++] != marker) return -1;
    size_t start = p;
    for (*n = 0; p < b->len; ++p) {
        char c = b->data[p];
        if (c == '\r') {
            if (p + 1 == b->len) return 0;
            if (p == start || b->data[p + 1] != '\n') return -1;
            *pos = p + 2;
            return 1;
        }
        if (c < '0' || c > '9' || (*n = *n * 10 + (c - '0')) > 65536) return -1;
    }
    return 0;
}

static int parse(const Buf *b, size_t *pos, Span *fields, size_t *count) {
    int r = number(b, pos, '*', count);
    if (r <= 0) return r;
    if (*count == 0 || *count > FIELDS) return -1;
    for (size_t i = 0; i < *count; ++i) {
        size_t n;
        if ((r = number(b, pos, '$', &n)) <= 0) return r;
        if (*pos + n + 2 > b->len) return 0;
        if (memcmp(b->data + *pos + n, "\r\n", 2)) return -1;
        fields[i] = (Span){b->data + *pos, n};
        *pos += n + 2;
    }
    return 1;
}

static int is(Span s, const char *word) {
    return s.len == strlen(word) && !strncasecmp(s.at, word, s.len);
}

static void increment(Conn *c, Span key) {
    char line[32], check[32];
    u64 hash;
    Entry *e = *slot(key, &hash);
    long long n = 0;
    if (e) {
        if (e->value_len >= sizeof line) goto invalid;
        memcpy(line, e->value, e->value_len);
        line[e->value_len] = 0;
        errno = 0;
        n = strtoll(line, NULL, 10);
        int size = snprintf(check, sizeof check, "%lld", n);
        if (errno || (size_t)size != e->value_len || memcmp(check, e->value, size)) goto invalid;
    }
    if (__builtin_add_overflow(n, 1, &n)) {
        text(&c->out, "-ERR increment or decrement would overflow\r\n");
        return;
    }
    int size = snprintf(line, sizeof line, ":%lld\r\n", n);
    put(key, line + 1, size - 3);
    add(&c->out, line, size);
    return;
invalid:
    text(&c->out, "-ERR value is not an integer or out of range\r\n");
}

static void execute(Conn *c, Span *f, size_t count) {
    char line[32];
    if (count == 1 && is(f[0], "PING")) {
        text(&c->out, "+PONG\r\n");
    } else if (count == 2 && is(f[0], "HELLO") && is(f[1], "3")) {
        c->resp3 = 1;
        text(&c->out, "%2\r\n$6\r\nserver\r\n$6\r\nhirsel\r\n$5\r\nproto\r\n:3\r\n");
    } else if (count == 3 && is(f[0], "SET")) {
        put(f[1], f[2].at, f[2].len);
        text(&c->out, "+OK\r\n");
    } else if (count == 2 && is(f[0], "INCR")) {
        increment(c, f[1]);
    } else if ((count == 2 && is(f[0], "GET")) || (count >= 2 && is(f[0], "MGET"))) {
        if (is(f[0], "MGET")) add(&c->out, line, snprintf(line, sizeof line, "*%zu\r\n", count - 1));
        for (size_t i = 1; i < count; ++i) {
            u64 hash;
            Entry *e = *slot(f[i], &hash);
            if (e) {
                add(&c->out, line, snprintf(line, sizeof line, "$%zu\r\n", e->value_len));
                add(&c->out, e->value, e->value_len);
                text(&c->out, "\r\n");
            } else {
                text(&c->out, c->resp3 ? "_\r\n" : "$-1\r\n");
            }
        }
    } else {
        text(&c->out, "-ERR unsupported command or arity\r\n");
    }
}

static int serve(Conn *c) {
    char data[8192];
    Span fields[FIELDS];
    ssize_t n = recv(c->fd, data, sizeof data, 0);
    if (n <= 0) return 0;
    add(&c->in, data, n);
    size_t used = 0, count;
    while (used < c->in.len) {
        size_t end = used;
        int r = parse(&c->in, &end, fields, &count);
        if (r == 0) break;
        if (r < 0) {
            text(&c->out, "-ERR protocol error\r\n");
            end = c->in.len;
        } else {
            execute(c, fields, count);
        }
        used = end;
        if (c->out.len >= FLUSH || used == c->in.len) {
            send_all(c->fd, c->out.data, c->out.len);
            c->out.len = 0;
        }
    }
    if (c->out.len) send_all(c->fd, c->out.data, c->out.len);
    c->out.len = 0;
    memmove(c->in.data, c->in.data + used, c->in.len - used);
    c->in.len -= used;
    return 1;
}

int main(int argc, char **argv) {
    CHECK(argc == 4);
    char *load[] = {argv[1], NULL, argv[2], argv[3], NULL};
    int listener, ep = epoll_create1(EPOLL_CLOEXEC), port = bound(SOCK_STREAM, 0, &listener);
    int pipe = start_load(load, port);
    struct epoll_event e = {.events = EPOLLIN, .data.ptr = &listener};
    CHECK(ep >= 0 && !epoll_ctl(ep, EPOLL_CTL_ADD, listener, &e));
    e.data.ptr = &pipe;
    CHECK(!epoll_ctl(ep, EPOLL_CTL_ADD, pipe, &e));
    for (;;) {
        struct epoll_event ready[64];
        int n = epoll_wait(ep, ready, 64, -1);
        CHECK(n > 0 || errno == EINTR);
        for (int i = 0; i < n; ++i) {
            if (ready[i].data.ptr == &pipe) return finish_load(pipe);
            if (ready[i].data.ptr == &listener) {
                Conn *c = calloc(1, sizeof *c);
                CHECK(c && (c->fd = accept4(listener, NULL, NULL, SOCK_CLOEXEC)) >= 0);
                nodelay(c->fd);
                e.data.ptr = c;
                CHECK(!epoll_ctl(ep, EPOLL_CTL_ADD, c->fd, &e));
                continue;
            }
            Conn *c = ready[i].data.ptr;
            if (serve(c)) continue;
            close(c->fd);
            free(c->in.data);
            free(c->out.data);
            free(c);
        }
    }
}
