#define _GNU_SOURCE
#include "net_linux.h"
#include <endian.h>
#include <errno.h>
#include <limits.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <stddef.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

_Static_assert(sizeof(struct epoll_event) == 12 && offsetof(struct epoll_event, data) == 4,
               "unexpected epoll event layout");

static int64_t result(int64_t rc) {
    return rc < 0 ? -errno : rc;
}

int64_t hs_net_tcp4(void) {
    return result(socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC, IPPROTO_TCP));
}

int64_t hs_net_tcp6(void) {
    return result(socket(AF_INET6, SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC, IPPROTO_TCP));
}

int64_t hs_net_nodelay(int fd) {
    int on = 1;
    return result(setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &on, sizeof on));
}

int64_t hs_net_v6only(int fd) {
    int on = 1;
    return result(setsockopt(fd, IPPROTO_IPV6, IPV6_V6ONLY, &on, sizeof on));
}

static struct sockaddr_in address4(uint32_t ip, uint16_t port) {
    return (struct sockaddr_in){
        .sin_family = AF_INET, .sin_port = htons(port), .sin_addr.s_addr = htonl(ip),
    };
}

static struct sockaddr_in6 address6(uint64_t hi, uint64_t lo, uint16_t port) {
    struct sockaddr_in6 addr = {.sin6_family = AF_INET6, .sin6_port = htons(port)};
    uint64_t words[] = {htobe64(hi), htobe64(lo)};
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
    return result(socket(AF_INET, SOCK_DGRAM | SOCK_NONBLOCK | SOCK_CLOEXEC, IPPROTO_UDP));
}

int64_t hs_net_udp6(void) {
    return result(socket(AF_INET6, SOCK_DGRAM | SOCK_NONBLOCK | SOCK_CLOEXEC, IPPROTO_UDP));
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
        *out = (struct hs_net_address){.hi = be64toh(words[0]),
                                       .lo = be64toh(words[1]),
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
    int child = accept4(fd, &addr.any, &len, SOCK_NONBLOCK | SOCK_CLOEXEC);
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

int64_t hs_net_poller(void) {
    return result(epoll_create1(EPOLL_CLOEXEC));
}

int64_t hs_net_watch(int ep, int fd, uint64_t tag) {
    struct epoll_event event = {
        .events = EPOLLET | EPOLLIN | EPOLLOUT | EPOLLRDHUP, .data.u64 = tag,
    };
    return result(epoll_ctl(ep, EPOLL_CTL_ADD, fd, &event));
}

int64_t hs_net_forget(int ep, int fd) {
    return result(epoll_ctl(ep, EPOLL_CTL_DEL, fd, NULL));
}

int64_t hs_net_poll(int ep, struct epoll_event *out, int capacity, int timeout_ms) {
    if (timeout_ms != 0 && timeout_ms != -1) return -EINVAL;
    return result(epoll_wait(ep, out, capacity, timeout_ms));
}
