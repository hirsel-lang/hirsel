#include "../../netload/net.h"

enum { BATCH = 64, PACKET = 1536, REPLY = 512 };

static const unsigned char zone[] = "\5bench\4test";

static int half(const unsigned char *p) {
    return p[0] << 8 | p[1];
}

/* Reads the name at `at` into `out` in lower case and returns where it ends, or 0. */
static size_t name(const unsigned char *in, size_t len, size_t at, unsigned char *out, size_t *size) {
    size_t end = 0, n = 0, limit = at;
    for (;;) {
        if (at >= len) return 0;
        int c = in[at];
        if (c >= 0xc0) {
            if (at + 1 >= len) return 0;
            size_t to = (c & 63) << 8 | in[at + 1];
            if (!end) end = at + 2;
            if (to >= limit || to < 12) return 0;
            at = limit = to;
            continue;
        }
        if (c > 63 || at + 1 + c > len || n + c + 1 > 255) return 0;
        out[n++] = c;
        for (int i = 1; i <= c; ++i) {
            unsigned char b = in[at + i];
            out[n++] = b >= 'A' && b <= 'Z' ? b + 32 : b;
        }
        at += c + 1;
        if (!c) break;
    }
    *size = n;
    return end ? end : at;
}

/* Every record after the question must be well formed. */
static int records(const unsigned char *in, size_t len, size_t at, int count) {
    unsigned char owner[256];
    size_t n;
    while (count--) {
        if (!(at = name(in, len, at, owner, &n)) || at + 10 > len) return 0;
        at += 10 + half(in + at + 8);
        if (at > len) return 0;
    }
    return at == len;
}

static size_t answer(const unsigned char *in, size_t len, unsigned char *out) {
    static const unsigned char a[] = {192, 0, 2, 1}, aaaa[16] = {0x20, 1, 13, 0xb8, [15] = 1},
                               txt[] = "\11benchmark";
    unsigned char owner[256];
    size_t n, end;
    if (len < 12 || half(in + 4) != 1 || half(in + 2) & 0xf800) return 0;
    if (!(end = name(in, len, 12, owner, &n)) || end + 4 > len || half(in + end + 2) != 1) return 0;
    if (!records(in, len, end + 4, half(in + 6) + half(in + 8) + half(in + 10))) return 0;
    int kind = half(in + end), found = n == sizeof zone && !memcmp(owner, zone, n);
    const unsigned char *data = NULL;
    size_t size = 0;
    if (found && kind == 1) data = a, size = sizeof a;
    if (found && kind == 28) data = aaaa, size = sizeof aaaa;
    if (found && kind == 16) data = txt, size = sizeof txt - 1;
    memcpy(out, in, 2);
    out[2] = 0x84 | (in[2] & 1);
    out[3] = found ? 0 : 3;
    memcpy(out + 4, "\0\1\0\0\0\0\0", 8);
    out[7] = data != NULL;
    memcpy(out + 12, owner, n);
    n += 12;
    memcpy(out + n, in + end, 4);
    n += 4;
    if (data) {
        memcpy(out + n, "\xc0\x0c", 2);
        memcpy(out + n + 2, in + end, 4);
        memcpy(out + n + 6, "\0\0\0\x3c\0", 5);
        out[n + 11] = size;
        memcpy(out + n + 12, data, size);
        n += 12 + size;
    }
    return n;
}

static void datagrams(int fd) {
    static unsigned char in[BATCH][PACKET], out[BATCH][REPLY];
    static struct sockaddr_in from[BATCH];
    struct mmsghdr got[BATCH], put[BATCH];
    struct iovec into[BATCH], of[BATCH];
    for (int i = 0; i < BATCH; ++i) {
        into[i] = (struct iovec){in[i], PACKET};
        got[i] = (struct mmsghdr){.msg_hdr = {.msg_name = &from[i],
                                              .msg_namelen = sizeof from[i],
                                              .msg_iov = &into[i],
                                              .msg_iovlen = 1}};
    }
    int n = recvmmsg(fd, got, BATCH, MSG_DONTWAIT, NULL), count = 0;
    CHECK(n > 0 || errno == EAGAIN);
    for (int i = 0; i < n; ++i) {
        size_t size = got[i].msg_hdr.msg_flags & MSG_TRUNC ? 0 : answer(in[i], got[i].msg_len, out[count]);
        if (!size) continue;
        of[count] = (struct iovec){out[count], size};
        put[count] = (struct mmsghdr){.msg_hdr = {.msg_name = &from[i],
                                                  .msg_namelen = sizeof from[i],
                                                  .msg_iov = &of[count],
                                                  .msg_iovlen = 1}};
        ++count;
    }
    for (int done = 0; done < count;) {
        int sent = sendmmsg(fd, put + done, count - done, 0);
        CHECK(sent > 0);
        done += sent;
    }
}

static int stream(int fd) {
    static unsigned char in[65535], out[REPLY + 2];
    unsigned char prefix[2];
    if (recv(fd, prefix, 2, MSG_WAITALL) != 2) return 0;
    size_t len = half(prefix), size;
    if (recv(fd, in, len, MSG_WAITALL) != (ssize_t)len || !(size = answer(in, len, out + 2))) return 0;
    out[0] = size >> 8;
    out[1] = size;
    send_all(fd, out, size + 2);
    return 1;
}

int main(int argc, char **argv) {
    CHECK(argc == 4);
    char at[16], *load[] = {argv[1], NULL, at, argv[2], argv[3], NULL};
    int udp, tcp, one = -1, ep = epoll_create1(EPOLL_CLOEXEC);
    snprintf(at, sizeof at, "%d", bound(SOCK_DGRAM, 0, &udp));
    int pipe = start_load(load, bound(SOCK_STREAM, 0, &tcp));
    int *watched[] = {&udp, &tcp, &pipe};
    CHECK(ep >= 0);
    for (int i = 0; i < 3; ++i) {
        struct epoll_event e = {.events = EPOLLIN, .data.ptr = watched[i]};
        CHECK(!epoll_ctl(ep, EPOLL_CTL_ADD, *watched[i], &e));
    }
    for (;;) {
        struct epoll_event ready[4];
        int n = epoll_wait(ep, ready, 4, -1);
        CHECK(n > 0 || errno == EINTR);
        for (int i = 0; i < n; ++i) {
            int *fd = ready[i].data.ptr;
            if (fd == &udp) {
                datagrams(udp);
            } else if (fd == &pipe) {
                return finish_load(pipe);
            } else if (fd == &tcp) {
                if (one >= 0) continue;
                CHECK((one = accept4(tcp, NULL, NULL, SOCK_CLOEXEC)) >= 0);
                nodelay(one);
                struct epoll_event e = {.events = EPOLLIN, .data.ptr = &one};
                CHECK(!epoll_ctl(ep, EPOLL_CTL_ADD, one, &e));
            } else if (!stream(one)) {
                close(one);
                one = -1;
            }
        }
    }
}
