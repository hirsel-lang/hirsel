#include "../../netload/net.h"
#include <strings.h>

enum { HEAD = 16384, ROOM = 65536, IDLE = 64 };

/* Where a chunked body is: in a size line, in data or its line end, or in the last lines. */
typedef enum { SIZE, EXTENSION, DATA, DATA_END, TRAILER, TRAILER_LINE, DONE } Part;

typedef struct Relay Relay;

typedef struct {
    Relay *relay;
    int fd, upstream, watched;
    uint32_t events;
} Side;

struct Relay {
    Side client, origin;
    size_t asked, len, sent;
    int answering, chunked;
    Part part;
    u64 left;
    char ask[HEAD + 1], data[ROOM + HEAD + 1];
};

static int ep, origin_port, idle[IDLE], idle_count;

static void watch(Side *s, uint32_t events) {
    struct epoll_event e = {.events = events, .data.ptr = s};
    if (s->watched && s->events == events) return;
    CHECK(!epoll_ctl(ep, s->watched ? EPOLL_CTL_MOD : EPOLL_CTL_ADD, s->fd, &e));
    s->watched = 1;
    s->events = events;
}

static int take_origin(void) {
    if (idle_count) return idle[--idle_count];
    struct sockaddr_in a = loopback(origin_port);
    int fd = socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
    CHECK(fd >= 0 && !connect(fd, (void *)&a, sizeof a));
    CHECK(!fcntl(fd, F_SETFL, O_NONBLOCK));
    nodelay(fd);
    return fd;
}

static void end_origin(Relay *r, int keep) {
    if (r->origin.fd < 0) return;
    if (r->origin.watched) CHECK(!epoll_ctl(ep, EPOLL_CTL_DEL, r->origin.fd, NULL));
    r->origin.watched = 0;
    if (keep && idle_count < IDLE) {
        idle[idle_count++] = r->origin.fd;
    } else {
        close(r->origin.fd);
    }
    r->origin.fd = -1;
}

static void drop(Relay *r) {
    end_origin(r, 0);
    close(r->client.fd);
    r->client.fd = -1;
}

static int is(const char *text, size_t n, const char *word) {
    return n == strlen(word) && !strncasecmp(text, word, n);
}

/* Whether the comma-separated `list` names the field. */
static int named(const char *list, size_t n, const char *field, size_t size) {
    for (const char *end = list + n; list < end;) {
        const char *stop = memchr(list, ',', end - list);
        if (!stop) stop = end;
        const char *a = list, *b = stop;
        while (a < b && *a == ' ') ++a;
        while (b > a && b[-1] == ' ') --b;
        if ((size_t)(b - a) == size && !strncasecmp(a, field, size)) return 1;
        list = stop + 1;
    }
    return 0;
}

/* Copies the head from `in` without the fields that hold for one hop, and returns its new size.
 * The framing fields of a reply stay, since its body is passed on as it came. */
static size_t rewrite(const char *in, const char *end, char *out, int reply, int *chunked, u64 *length) {
    const char *listed = NULL, *p = memchr(in, '\n', end - in) + 1, *first = p;
    size_t listed_len = 0, n = p - in;
    memcpy(out, in, n);
    for (const char *q; p < end; p = q) {
        q = (const char *)memchr(p, '\n', end - p) + 1;
        if (q - p > 11 && !strncasecmp(p, "Connection:", 11)) {
            listed = p + 11;
            listed_len = q - 2 - listed;
        }
    }
    for (const char *q; (p = first) < end; first = q) {
        q = (const char *)memchr(p, '\n', end - p) + 1;
        const char *colon = memchr(p, ':', q - p);
        if (!colon) return 0;
        size_t name = colon - p;
        const char *value = colon + 1;
        while (*value == ' ') ++value;
        size_t size = q - 2 - value;
        if (is(p, name, "Transfer-Encoding")) {
            if (!is(value, size, "chunked")) return 0;
            *chunked = 1;
            if (!reply) return 0;
        } else if (is(p, name, "Content-Length")) {
            *length = strtoull(value, NULL, 10);
            if (!reply && *length) return 0;
        } else if (is(p, name, "Connection") || is(p, name, "Keep-Alive") || is(p, name, "TE") ||
                   is(p, name, "Trailer") || is(p, name, "Upgrade") ||
                   is(p, name, "Proxy-Connection") || (!reply && is(p, name, "Host")) ||
                   (listed && named(listed, listed_len, p, name))) {
            continue;
        }
        memcpy(out + n, p, q - p);
        n += q - p;
    }
    if (!reply) n += sprintf(out + n, "Host: 127.0.0.1:%d\r\n", origin_port);
    memcpy(out + n, "\r\n", 2);
    return n + 2;
}

/* Follows the framing of `n` body bytes and returns how many belong to this reply. */
static size_t follow(Relay *r, const char *data, size_t n) {
    size_t at = 0;
    if (!r->chunked) {
        size_t part = r->left < n ? r->left : n;
        r->left -= part;
        if (!r->left) r->part = DONE;
        return part;
    }
    while (at < n && r->part != DONE) {
        char c = data[at];
        switch (r->part) {
        case SIZE:
            ++at;
            if (c >= '0' && c <= '9') r->left = r->left * 16 + (c - '0');
            else if ((c | 32) >= 'a' && (c | 32) <= 'f') r->left = r->left * 16 + ((c | 32) - 'a' + 10);
            else if (c == '\n') r->part = r->left ? DATA : TRAILER;
            else r->part = EXTENSION;
            break;
        case EXTENSION:
            ++at;
            if (c == '\n') r->part = r->left ? DATA : TRAILER;
            break;
        case DATA: {
            size_t part = r->left < n - at ? r->left : n - at;
            at += part;
            if (!(r->left -= part)) r->part = DATA_END;
            break;
        }
        case DATA_END:
            ++at;
            if (c == '\n') r->part = SIZE;
            break;
        case TRAILER:
            ++at;
            if (c == '\n') r->part = DONE;
            else if (c != '\r') r->part = TRAILER_LINE;
            break;
        case TRAILER_LINE:
            ++at;
            if (c == '\n') r->part = TRAILER;
            break;
        case DONE: break;
        }
    }
    return at;
}

/* Writes what is held for the client. While some is left, nothing more is read from the origin. */
static int flush(Relay *r) {
    while (r->sent < r->len) {
        ssize_t n = send(r->client.fd, r->data + r->sent, r->len - r->sent, MSG_NOSIGNAL);
        if (n < 0 && errno == EAGAIN) {
            watch(&r->client, EPOLLOUT);
            if (r->origin.fd >= 0) watch(&r->origin, 0);
            return 1;
        }
        if (n <= 0) return 0;
        r->sent += n;
    }
    r->sent = r->len = 0;
    if (r->part == DONE && r->answering) {
        end_origin(r, 1);
        r->answering = 0;
    }
    watch(&r->client, EPOLLIN);
    if (r->origin.fd >= 0) watch(&r->origin, EPOLLIN);
    return 1;
}

static int from_client(Relay *r) {
    char out[HEAD + 64];
    ssize_t n = recv(r->client.fd, r->ask + r->asked, HEAD - r->asked, 0);
    if (n < 0 && errno == EAGAIN) return 1;
    if (n <= 0 || r->origin.fd >= 0) return 0;
    r->ask[r->asked += n] = 0;
    char *end = strstr(r->ask, "\r\n\r\n");
    if (!end) return r->asked < HEAD;
    int chunked = 0;
    u64 length = 0;
    if (strncmp(r->ask, "GET /bytes/", 11) || end + 4 != r->ask + r->asked) return 0;
    size_t size = rewrite(r->ask, end + 2, out, 0, &chunked, &length);
    if (!size) return 0;
    r->origin.fd = take_origin();
    r->asked = 0;
    send_all(r->origin.fd, out, size);
    watch(&r->origin, EPOLLIN);
    return 1;
}

static int from_origin(Relay *r) {
    size_t room = r->answering ? ROOM : HEAD - r->len;
    ssize_t n = recv(r->origin.fd, r->data + r->len, room, 0);
    if (n < 0 && errno == EAGAIN) return 1;
    if (n <= 0) return 0;
    if (r->answering) {
        if (follow(r, r->data, n) != (size_t)n) return 0;
        r->len = n;
        return flush(r);
    }
    char head[HEAD + 64];
    r->data[r->len += n] = 0;
    char *end = strstr(r->data, "\r\n\r\n");
    if (!end) return r->len < HEAD;
    r->chunked = 0;
    r->left = 0;
    size_t size = rewrite(r->data, end + 2, head, 1, &r->chunked, &r->left);
    if (!size) return 0;
    size_t rest = r->data + r->len - (end + 4);
    r->part = r->chunked || r->left ? SIZE : DONE;
    if (r->chunked) r->left = 0;
    if (follow(r, end + 4, rest) != rest) return 0;
    memmove(r->data + size, end + 4, rest);
    memcpy(r->data, head, size);
    r->len = size + rest;
    r->answering = 1;
    return flush(r);
}

int main(int argc, char **argv) {
    CHECK(argc == 4);
    char *load[] = {argv[1], NULL, argv[2], argv[3], NULL}, digit;
    int listener, pipe = start_load(load, bound(SOCK_STREAM, 0, &listener));
    while (read(pipe, &digit, 1) == 1 && digit != '\n') origin_port = origin_port * 10 + (digit - '0');
    CHECK(origin_port && (ep = epoll_create1(EPOLL_CLOEXEC)) >= 0);
    struct epoll_event e = {.events = EPOLLIN, .data.ptr = &listener};
    CHECK(!epoll_ctl(ep, EPOLL_CTL_ADD, listener, &e));
    e.data.ptr = &pipe;
    CHECK(!epoll_ctl(ep, EPOLL_CTL_ADD, pipe, &e));
    for (;;) {
        struct epoll_event ready[64];
        Relay *gone[64];
        int n = epoll_wait(ep, ready, 64, -1), dropped = 0;
        CHECK(n > 0 || errno == EINTR);
        for (int i = 0; i < n; ++i) {
            if (ready[i].data.ptr == &pipe) return finish_load(pipe);
            if (ready[i].data.ptr == &listener) {
                Relay *r = calloc(1, sizeof *r);
                CHECK(r);
                r->client = (Side){.relay = r, .fd = accept4(listener, NULL, NULL, SOCK_CLOEXEC | SOCK_NONBLOCK)};
                r->origin = (Side){.relay = r, .fd = -1, .upstream = 1};
                CHECK(r->client.fd >= 0);
                nodelay(r->client.fd);
                watch(&r->client, EPOLLIN);
                continue;
            }
            Side *s = ready[i].data.ptr;
            Relay *r = s->relay;
            if (s->fd < 0) continue;
            int ok = s->upstream ? r->len > r->sent && r->answering ? 1 : from_origin(r)
                     : ready[i].events & EPOLLOUT                   ? flush(r)
                                                                    : from_client(r);
            if (ok) continue;
            drop(r);
            gone[dropped++] = r;
        }
        for (int i = 0; i < dropped; ++i) free(gone[i]);
    }
}
