static int64_t result(int64_t rc) {
    return rc < 0 ? -errno : rc;
}

struct option {
    int level;
    int name;
    uint32_t max;
};

static const struct option settings[] = {
    [HS_RECV_BYTES] = {SOL_SOCKET, SO_RCVBUF, INT_MAX},
    [HS_SEND_BYTES] = {SOL_SOCKET, SO_SNDBUF, INT_MAX},
    [HS_NODELAY] = {IPPROTO_TCP, TCP_NODELAY, 1},
    [HS_KEEPALIVE] = {SOL_SOCKET, SO_KEEPALIVE, 1},
    [HS_KEEP_INTERVAL] = {IPPROTO_TCP, TCP_KEEPINTVL, INT_MAX},
    [HS_KEEP_COUNT] = {IPPROTO_TCP, TCP_KEEPCNT, INT_MAX},
    [HS_NOTSENT_LOWAT] = {IPPROTO_TCP, TCP_NOTSENT_LOWAT, INT_MAX},
#ifdef __APPLE__
    [HS_KEEP_IDLE] = {IPPROTO_TCP, TCP_KEEPALIVE, INT_MAX},
#else
    [HS_KEEP_IDLE] = {IPPROTO_TCP, TCP_KEEPIDLE, INT_MAX},
    [HS_QUICK_ACK] = {IPPROTO_TCP, TCP_QUICKACK, 1},
    [HS_USER_TIMEOUT] = {IPPROTO_TCP, TCP_USER_TIMEOUT, INT_MAX},
    [HS_BUSY_POLL] = {SOL_SOCKET, SO_BUSY_POLL, INT_MAX},
#endif
};

int64_t hs_net_configure(int fd, uint8_t option, uint32_t value) {
    if (option >= sizeof settings / sizeof *settings) return -ENOPROTOOPT;
    struct option opt = settings[option];
    if (value > opt.max) return -EINVAL;
    return result(setsockopt(fd, opt.level, opt.name, &value, sizeof value));
}

int64_t hs_net_readback(int fd, uint8_t option) {
    if (option >= sizeof settings / sizeof *settings) return -ENOPROTOOPT;
    struct option opt = settings[option];
    uint32_t value;
    socklen_t len = sizeof value;
    if (getsockopt(fd, opt.level, opt.name, &value, &len)) return -errno;
    if (len != sizeof value) return -EIO;
    return value;
}

int64_t hs_net_tcp4(void) {
    return result(open_socket(AF_INET, SOCK_STREAM, IPPROTO_TCP));
}

int64_t hs_net_tcp6(void) {
    return result(open_socket(AF_INET6, SOCK_STREAM, IPPROTO_TCP));
}

int64_t hs_net_nodelay(int fd) {
    return hs_net_configure(fd, HS_NODELAY, 1);
}

int64_t hs_net_v6only(int fd) {
    int on = 1;
    return result(setsockopt(fd, IPPROTO_IPV6, IPV6_V6ONLY, &on, sizeof on));
}

static struct sockaddr_in address4(uint32_t ip, uint16_t port) {
    struct sockaddr_in addr = {
        .sin_family = AF_INET, .sin_port = htons(port), .sin_addr.s_addr = htonl(ip),
    };
#ifdef __APPLE__
    addr.sin_len = sizeof addr;
#endif
    return addr;
}

static struct sockaddr_in6 address6(uint64_t hi, uint64_t lo, uint16_t port) {
    struct sockaddr_in6 addr = {.sin6_family = AF_INET6, .sin6_port = htons(port)};
#ifdef __APPLE__
    addr.sin6_len = sizeof addr;
#endif
    uint64_t words[] = {network_word(hi), network_word(lo)};
    memcpy(&addr.sin6_addr, words, sizeof words);
    return addr;
}

int64_t hs_net_connect4(int fd, uint32_t ip, uint16_t port) {
    struct sockaddr_in addr = address4(ip, port);
    return result(connect(fd, (const struct sockaddr *)&addr, sizeof addr));
}

int64_t hs_net_connect6(int fd, uint64_t hi, uint64_t lo, uint16_t port) {
    struct sockaddr_in6 addr = address6(hi, lo, port);
    return result(connect(fd, (const struct sockaddr *)&addr, sizeof addr));
}

int64_t hs_net_pending_error(int fd) {
    int code;
    socklen_t len = sizeof code;
    if (getsockopt(fd, SOL_SOCKET, SO_ERROR, &code, &len)) return -errno;
    return len == sizeof code ? code : -EIO;
}

int64_t hs_net_peer(int fd) {
    struct sockaddr_storage addr;
    socklen_t len = sizeof addr;
    return result(getpeername(fd, (struct sockaddr *)&addr, &len));
}

int64_t hs_net_send_pair(int fd, const void *a, uint64_t an, const void *b, uint64_t bn) {
    if (an > SSIZE_MAX || bn > SSIZE_MAX - an) return -EINVAL;
    struct iovec spans[] = {{(void *)a, an}, {(void *)b, bn}};
    struct msghdr msg = {.msg_iov = spans, .msg_iovlen = 2};
    return result(sendmsg(fd, &msg, MSG_DONTWAIT | MSG_NOSIGNAL));
}

int64_t hs_net_recv(int fd, void *out, uint64_t room) {
    if (room > SSIZE_MAX) return -EINVAL;
    return result(recv(fd, out, room, MSG_DONTWAIT));
}

int64_t hs_net_shutdown_write(int fd) {
    return result(shutdown(fd, SHUT_WR));
}

_Static_assert(sizeof(struct hs_net_address) == 24 && offsetof(struct hs_net_address, port) == 16 &&
                   offsetof(struct hs_net_address, family) == 18,
               "unexpected address layout");

int64_t hs_net_udp4(void) {
    return result(open_socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP));
}

int64_t hs_net_udp6(void) {
    return result(open_socket(AF_INET6, SOCK_DGRAM, IPPROTO_UDP));
}

int64_t hs_net_reuse_address(int fd) {
    int on = 1;
    return result(setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &on, sizeof on));
}

int64_t hs_net_bind4(int fd, uint32_t ip, uint16_t port) {
    struct sockaddr_in addr = address4(ip, port);
    return result(bind(fd, (const struct sockaddr *)&addr, sizeof addr));
}

int64_t hs_net_bind6(int fd, uint64_t hi, uint64_t lo, uint16_t port) {
    struct sockaddr_in6 addr = address6(hi, lo, port);
    return result(bind(fd, (const struct sockaddr *)&addr, sizeof addr));
}

int64_t hs_net_listen(int fd, uint16_t backlog) {
    return result(listen(fd, backlog));
}

union endpoint {
    struct sockaddr any;
    struct sockaddr_in v4;
    struct sockaddr_in6 v6;
};

static int decode(const union endpoint *addr, socklen_t len, struct hs_net_address *out) {
    if (len == sizeof addr->v4 && addr->any.sa_family == AF_INET) {
        *out = (struct hs_net_address){.lo = ntohl(addr->v4.sin_addr.s_addr),
                                       .port = ntohs(addr->v4.sin_port)};
    } else if (len == sizeof addr->v6 && addr->any.sa_family == AF_INET6) {
        uint64_t words[2];
        memcpy(words, &addr->v6.sin6_addr, sizeof words);
        *out = (struct hs_net_address){.hi = network_word(words[0]),
                                       .lo = network_word(words[1]),
                                       .port = ntohs(addr->v6.sin6_port),
                                       .family = 1};
    } else {
        return -EAFNOSUPPORT;
    }
    return 0;
}

int64_t hs_net_accept(int fd, struct hs_net_address *out) {
    union endpoint addr;
    socklen_t len = sizeof addr;
    int child = accept_child(fd, &addr.any, &len);
    if (child < 0) return -errno;
    int rc = decode(&addr, len, out);
    if (rc < 0) {
        close(child);
        return rc;
    }
    return child;
}

int64_t hs_net_local_address(int fd, struct hs_net_address *out) {
    union endpoint addr;
    socklen_t len = sizeof addr;
    if (getsockname(fd, &addr.any, &len)) return -errno;
    return decode(&addr, len, out);
}

int64_t hs_net_peer_address(int fd, struct hs_net_address *out) {
    union endpoint addr;
    socklen_t len = sizeof addr;
    if (getpeername(fd, &addr.any, &len)) return -errno;
    return decode(&addr, len, out);
}

int64_t hs_net_unix_stream(void) {
    return result(open_socket(AF_UNIX, SOCK_STREAM, 0));
}

int64_t hs_net_unix_datagram(void) {
    return result(open_socket(AF_UNIX, SOCK_DGRAM, 0));
}

static int leaf_ok(const char *name, size_t n) {
    return n && n < sizeof(((struct sockaddr_un *)0)->sun_path) &&
           !(n == 1 && name[0] == '.') && !(n == 2 && !memcmp(name, "..", 2)) &&
           !memchr(name, '/', n) && !memchr(name, 0, n);
}

int64_t hs_net_unix_parent(int root, const void *path, uint64_t len) {
    char name[sizeof(((struct sockaddr_un *)0)->sun_path)];
    if (!len || len >= sizeof name) return -EACCES;
    memcpy(name, path, len);
    size_t start = 0;
    for (size_t i = 0; i <= len; ++i) {
        if (i == len || name[i] == '/') {
            if (!leaf_ok(name + start, i - start)) return -EACCES;
            if (i == len) break;
            start = i + 1;
        }
    }
    if (!start) return open_parent(root, ".");
    name[start - 1] = 0;
    return open_parent(root, name);
}

int64_t hs_net_unix_accept(int fd) {
    return result(accept_child(fd, NULL, NULL));
}

#include "net_udp.inc"
