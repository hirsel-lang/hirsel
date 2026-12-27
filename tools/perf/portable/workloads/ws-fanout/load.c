#include "../../netload/net.h"

enum { SIZE = 128, MOST = 4096 };

typedef struct {
    int fd;
    size_t got;
    u64 digest;
    unsigned char data[SIZE + 4];
} Client;

static Client clients[MOST + 1];

/* The key and its answer are the example of RFC 6455, section 1.3. */
static int upgrade(int port) {
    static const char hello[] = "GET /hirsel HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\n"
                                "Connection: Upgrade\r\nSec-WebSocket-Version: 13\r\n"
                                "Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n"
                                "Sec-WebSocket-Protocol: hirsel.17\r\n\r\n";
    char head[2048];
    size_t n = 0;
    int fd = dial(SOCK_STREAM, port);
    send_all(fd, hello, sizeof hello - 1);
    do {
        CHECK(n < sizeof head - 1 && recv(fd, head + n, 1, 0) == 1);
        head[++n] = 0;
    } while (n < 4 || memcmp(head + n - 4, "\r\n\r\n", 4));
    CHECK(!strncmp(head, "HTTP/1.1 101 ", 13));
    CHECK(strcasestr(head, "\r\nSec-WebSocket-Accept: "));
    CHECK(strstr(head, ": s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n"));
    CHECK(strcasestr(head, "\r\nSec-WebSocket-Protocol: hirsel.17\r\n"));
    return fd;
}

static size_t masked(unsigned char *out, int first, const unsigned char *data, size_t n) {
    static const unsigned char mask[4] = {0x37, 0xfa, 0x21, 0x3d};
    size_t at = 0;
    out[at++] = first;
    if (n < 126) {
        out[at++] = 0x80 | n;
    } else {
        out[at++] = 0x80 | 126;
        out[at++] = n >> 8;
        out[at++] = n;
    }
    memcpy(out + at, mask, 4);
    at += 4;
    for (size_t i = 0; i < n; ++i) out[at++] = data[i] ^ mask[i % 4];
    return at;
}

static void payload(unsigned char *out, int message) {
    for (int i = 0; i < SIZE; ++i) out[i] = i * 37 + message * 19;
}

/* Every subscriber gets the message once before the next one is sent. */
static void broadcast(int ep, int count, int message) {
    unsigned char want[SIZE + 4] = {0x82, 126, 0, SIZE}, wire[SIZE + 8];
    payload(want + 4, message);
    send_all(clients[count].fd, wire, masked(wire, 0x82, want + 4, SIZE));
    for (int left = count; left;) {
        struct epoll_event ready[256];
        int n = epoll_wait(ep, ready, 256, 20000);
        CHECK(n > 0);
        for (int i = 0; i < n; ++i) {
            Client *c = ready[i].data.ptr;
            ssize_t got = recv(c->fd, c->data + c->got, sizeof c->data - c->got, 0);
            CHECK(got > 0);
            c->got += got;
            if (c->got < sizeof c->data) continue;
            CHECK(!memcmp(c->data, want, sizeof want));
            c->digest = fnv(c->digest, c->data, sizeof c->data);
            c->got = 0;
            --left;
        }
    }
}

/* A message in three fragments around a ping, written one byte at a time. */
static void verify(int count) {
    static const unsigned char text[] = "alpha-beta-gamma";
    unsigned char wire[128], want[2 + 16] = {0x82, 16}, pong[] = {0x8a, 2, 'h', 'i'};
    size_t n = masked(wire, 0x02, text, 6);
    n += masked(wire + n, 0x89, (const unsigned char *)"hi", 2);
    n += masked(wire + n, 0x00, text + 6, 5);
    n += masked(wire + n, 0x80, text + 11, 5);
    memcpy(want + 2, text, 16);
    for (size_t i = 0; i < n; ++i) send_all(clients[count].fd, wire + i, 1);
    expect(clients[count].fd, pong, sizeof pong);
    for (int i = 0; i < count; ++i) expect(clients[i].fd, want, sizeof want);
}

static void leave(int count) {
    static const unsigned char normal[] = {3, 232}, want[] = {0x88, 2, 3, 232};
    unsigned char wire[16];
    char rest;
    send_all(clients[count].fd, wire, masked(wire, 0x88, normal, 2));
    for (int i = 0; i <= count; ++i) {
        expect(clients[i].fd, want, sizeof want);
        CHECK(recv(clients[i].fd, &rest, 1, 0) == 0);
    }
}

int main(int argc, char **argv) {
    CHECK(argc == 4);
    int port = atoi(argv[1]), count = atoi(argv[2]), messages = atoi(argv[3]);
    CHECK(count > 0 && count <= MOST && messages > 0);
    load_begin();
    int ep = epoll_create1(EPOLL_CLOEXEC);
    CHECK(ep >= 0);
    for (int i = 0; i <= count; ++i) {
        clients[i] = (Client){.fd = upgrade(port), .digest = 14695981039346656037ull};
        struct epoll_event e = {.events = EPOLLIN, .data.ptr = &clients[i]};
        if (i < count) CHECK(!epoll_ctl(ep, EPOLL_CTL_ADD, clients[i].fd, &e));
    }
    verify(count);
    broadcast(ep, count, 0);
    measure_start();
    for (int i = 1; i <= messages; ++i) broadcast(ep, count, i);
    u64 h = 14695981039346656037ull;
    for (int i = 0; i < count; ++i) h = fnv(h, &clients[i].digest, sizeof clients[i].digest);
    u64 ops = (u64)count * messages;
    measure_end(ops, ops * (SIZE + 4), h);
    leave(count);
    return 0;
}
