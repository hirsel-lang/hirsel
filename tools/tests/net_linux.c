#define _GNU_SOURCE
#include "net_linux.h"
#undef NDEBUG
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

static void enabled(int fd, int level, int name) {
    int value;
    socklen_t len = sizeof value;
    assert(!getsockopt(fd, level, name, &value, &len));
    assert(len == sizeof value && value == 1);
}

static void edge(int ep, uint64_t tag, uint32_t mask) {
    struct epoll_event event;
    do {
        assert(hs_net_poll(ep, &event, 1, -1) == 1);
        assert(event.data.u64 == tag);
    } while (!(event.events & mask));
}

static void loopback(int family) {
    int v6 = family == AF_INET6;
    int listener = socket(family, SOCK_STREAM | SOCK_CLOEXEC, IPPROTO_TCP);
    assert(listener >= 0);
    struct sockaddr_in v4 = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    struct sockaddr_in6 addr6 = {.sin6_family = AF_INET6, .sin6_addr = IN6ADDR_LOOPBACK_INIT};
    struct sockaddr *addr = v6 ? (struct sockaddr *)&addr6 : (struct sockaddr *)&v4;
    socklen_t len = v6 ? sizeof addr6 : sizeof v4;
    assert(bind(listener, addr, len) == 0 && listen(listener, 1) == 0);
    assert(getsockname(listener, addr, &len) == 0);
    uint16_t port = ntohs(v6 ? addr6.sin6_port : v4.sin_port);
    int ep = hs_net_poller();
    assert(ep >= 0 && fcntl(ep, F_GETFD) == FD_CLOEXEC);
    int fd = v6 ? hs_net_tcp6() : hs_net_tcp4();
    assert(fd >= 0 && fcntl(fd, F_GETFD) == FD_CLOEXEC);
    assert(fcntl(fd, F_GETFL) & O_NONBLOCK);
    if (v6) {
        assert(hs_net_v6only(fd) == 0);
        enabled(fd, IPPROTO_IPV6, IPV6_V6ONLY);
    }
    assert(hs_net_nodelay(fd) == 0);
    enabled(fd, IPPROTO_TCP, TCP_NODELAY);
    assert(hs_net_pending_error(fd) == 0 && hs_net_peer(fd) == -ENOTCONN);
    int64_t rc = v6 ? hs_net_connect6(fd, 0, 1, port) : hs_net_connect4(fd, 0x7f000001, port);
    assert(rc == 0 || rc == -EINPROGRESS);
    uint64_t tag = UINT64_C(0x812345abcd000017);
    assert(hs_net_watch(ep, fd, tag) == 0);
    assert(hs_net_watch(ep, fd, tag + 1) == -EEXIST);
    edge(ep, tag, EPOLLOUT);
    assert(hs_net_pending_error(fd) == 0 && hs_net_peer(fd) == 0);
    int peer = accept(listener, NULL, NULL);
    assert(peer >= 0);
    char bytes[8] = {0};
    assert(hs_net_recv(fd, bytes, 2) == -EAGAIN);
    assert(hs_net_send_pair(fd, "abc", 3, "def", 3) == 6);
    assert(hs_net_shutdown_write(fd) == 0);
    assert(recv(peer, bytes, sizeof bytes, MSG_WAITALL) == 6 && !memcmp(bytes, "abcdef", 6));
    assert(hs_net_send_pair(fd, NULL, 0, "x", 1) == -EPIPE);
    assert(send(peer, "OK", 2, 0) == 2);
    assert(shutdown(peer, SHUT_WR) == 0);
    edge(ep, tag, EPOLLRDHUP);
    assert(hs_net_recv(fd, bytes, 2) == 2 && !memcmp(bytes, "OKcdef", 6));
    assert(hs_net_recv(fd, bytes, 2) == 0);
    assert(hs_net_forget(ep, fd) == 0);
    assert(hs_net_forget(ep, fd) == -ENOENT);
    struct epoll_event event;
    assert(hs_net_poll(ep, &event, 1, 0) == 0);
    assert(hs_net_poll(ep, &event, 1, 1) == -EINVAL);
    close(peer);
    close(fd);
    close(listener);
    close(ep);
}

static void bound_endpoints(int v6) {
    int listener = v6 ? hs_net_tcp6() : hs_net_tcp4();
    int udp = v6 ? hs_net_udp6() : hs_net_udp4();
    assert(listener >= 0 && udp >= 0);
    assert(fcntl(udp, F_GETFD) == FD_CLOEXEC && (fcntl(udp, F_GETFL) & O_NONBLOCK));
    if (v6) assert(!hs_net_v6only(listener) && !hs_net_v6only(udp));
    assert(!hs_net_reuse_address(listener));
    enabled(listener, SOL_SOCKET, SO_REUSEADDR);
    assert(!(v6 ? hs_net_bind6(listener, 0, 1, 0) : hs_net_bind4(listener, 0x7f000001, 0)));
    assert(!(v6 ? hs_net_bind6(udp, 0, 1, 0) : hs_net_bind4(udp, 0x7f000001, 0)));
    struct hs_net_address server, client, datagram;
    assert(!hs_net_local_address(listener, &server) && !hs_net_local_address(udp, &datagram));
    assert(server.family == v6 && server.port && !server.hi && server.lo == (v6 ? 1 : 0x7f000001));
    assert(datagram.family == v6 && datagram.port && !datagram.hi && datagram.lo == server.lo);
    assert(hs_net_peer_address(udp, &client) == -ENOTCONN);
    assert(!hs_net_listen(listener, 2));
    assert(hs_net_accept(listener, &client) == -EAGAIN);

    int peer = socket(v6 ? AF_INET6 : AF_INET, SOCK_STREAM | SOCK_CLOEXEC, IPPROTO_TCP);
    assert(peer >= 0);
    struct sockaddr_in v4 = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK),
                             .sin_port = htons(server.port)};
    struct sockaddr_in6 addr6 = {.sin6_family = AF_INET6, .sin6_addr = IN6ADDR_LOOPBACK_INIT,
                                 .sin6_port = htons(server.port)};
    assert(!connect(peer, v6 ? (struct sockaddr *)&addr6 : (struct sockaddr *)&v4,
                    v6 ? sizeof addr6 : sizeof v4));
    int accepted = hs_net_accept(listener, &client);
    assert(accepted >= 0 && fcntl(accepted, F_GETFD) == FD_CLOEXEC);
    assert(fcntl(accepted, F_GETFL) & O_NONBLOCK);
    struct hs_net_address readback;
    assert(!hs_net_peer_address(accepted, &readback));
    assert(client.port && client.family == v6 && !client.hi && client.lo == server.lo);
    assert(!memcmp(&readback, &client, sizeof client));
    socklen_t len = v6 ? sizeof addr6 : sizeof v4;
    assert(!getsockname(peer, v6 ? (struct sockaddr *)&addr6 : (struct sockaddr *)&v4, &len));
    assert(client.port == ntohs(v6 ? addr6.sin6_port : v4.sin_port));
    assert(!hs_net_local_address(accepted, &readback));
    assert(!memcmp(&readback, &server, sizeof server));
    close(accepted);
    close(peer);
    close(udp);
    close(listener);
}

int main(void) {
    alarm(10);
    loopback(AF_INET);
    loopback(AF_INET6);
    bound_endpoints(0);
    bound_endpoints(1);
}
