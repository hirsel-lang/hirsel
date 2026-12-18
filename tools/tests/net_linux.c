#define _GNU_SOURCE
#include "net_linux.h"
#undef NDEBUG
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <linux/net_tstamp.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/socket.h>
#include <unistd.h>

static void enabled(int fd, int level, int name) {
    int value;
    socklen_t len = sizeof value;
    assert(!getsockopt(fd, level, name, &value, &len));
    assert(len == sizeof value && value == 1);
}

static void options(int fd) {
    assert(hs_net_configure(fd, UINT8_MAX, 1) == -ENOPROTOOPT);
    assert(hs_net_readback(fd, UINT8_MAX) == -ENOPROTOOPT);
    assert(hs_net_configure(fd, HS_RECV_BYTES, UINT32_MAX) == -EINVAL);
    assert(hs_net_configure(fd, HS_NODELAY, 2) == -EINVAL);
    assert(!hs_net_configure(fd, HS_RECV_BYTES, 8192));
    assert(!hs_net_configure(fd, HS_SEND_BYTES, 8192));
    assert(hs_net_readback(fd, HS_RECV_BYTES) >= 16384);
    assert(hs_net_readback(fd, HS_SEND_BYTES) >= 16384);
    assert(!hs_net_configure(fd, HS_KEEP_IDLE, 120));
    assert(!hs_net_configure(fd, HS_KEEP_INTERVAL, 50));
    assert(!hs_net_configure(fd, HS_KEEP_COUNT, 7));
    assert(!hs_net_configure(fd, HS_KEEPALIVE, 1));
    enabled(fd, SOL_SOCKET, SO_KEEPALIVE);
    assert(hs_net_readback(fd, HS_KEEP_IDLE) == 120);
    assert(hs_net_readback(fd, HS_KEEP_INTERVAL) == 50);
    assert(hs_net_readback(fd, HS_KEEP_COUNT) == 7);
    assert(!hs_net_configure(fd, HS_USER_TIMEOUT, 13000));
    assert(hs_net_readback(fd, HS_USER_TIMEOUT) == 13000);
    assert(!hs_net_configure(fd, HS_NOTSENT_LOWAT, 4096));
    assert(hs_net_readback(fd, HS_NOTSENT_LOWAT) == 4096);
    assert(!hs_net_configure(fd, HS_QUICK_ACK, 1));
    assert(hs_net_readback(fd, HS_BUSY_POLL) == 0);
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

static void stamped(int peer, int accepted) {
    const unsigned mode = SOF_TIMESTAMPING_SOFTWARE | SOF_TIMESTAMPING_RX_SOFTWARE |
                          SOF_TIMESTAMPING_OPT_ID | SOF_TIMESTAMPING_OPT_TSONLY;
    const unsigned tx = SOF_TIMESTAMPING_TX_SCHED | SOF_TIMESTAMPING_TX_SOFTWARE |
                        SOF_TIMESTAMPING_TX_ACK;
    assert(hs_net_stamp_mode(accepted, mode | tx) == -EINVAL);
    assert(!hs_net_stamp_mode(accepted, mode));
    struct hs_net_stamp event = {.stage = 37};
    char data[8] = {0};
    assert(hs_net_recv_stamped(accepted, data, 8, &event) == -EAGAIN && event.stage == 37);
    assert(send(peer, "rx", 2, 0) == 2);
    assert(hs_net_recv_stamped(accepted, data, 8, &event) == 2 && !memcmp(data, "rx", 2));
    assert(event.sw_sec > 0 && event.sw_nsec >= 0 && event.sw_nsec < 1000000000);
    assert(!event.hw_sec && !event.hw_nsec);
    assert(hs_net_send_pair(accepted, "ab", 2, NULL, 0) == 2);
    assert(recv(peer, data, 2, MSG_WAITALL) == 2 && !memcmp(data, "ab", 2));
    assert(hs_net_tx_event(accepted, &event) == -EAGAIN);
    assert(hs_net_send_stamped(accepted, "c", 1, "de", 2, mode) == -EINVAL);
    assert(hs_net_send_stamped(accepted, "c", 1, "de", 2, tx) == 3);
    assert(recv(peer, data, 3, MSG_WAITALL) == 3 && !memcmp(data, "cde", 3));
    unsigned seen = 0;
    for (int i = 0; i < 3; ++i) {
        struct pollfd item = {.fd = accepted, .events = POLLERR};
        assert(poll(&item, 1, 2000) == 1 && (item.revents & POLLERR));
        assert(hs_net_tx_event(accepted, &event) == 0);
        assert(event.seq == 4 && event.stage <= 2 && event.sw_sec > 0 && !event.hw_sec);
        seen |= 1u << event.stage;
    }
    assert(seen == 7 && hs_net_tx_event(accepted, &event) == -EAGAIN);
    assert(!hs_net_pending_error(accepted));
}

static void datagrams(int fd, struct hs_net_address peer) {
    assert(!hs_net_udp_setup(fd, peer.family, 0));
    int channel = peer.family ? IPPROTO_IPV6 : IPPROTO_IP;
    int opt = peer.family ? IPV6_MTU_DISCOVER : IP_MTU_DISCOVER;
    int mode;
    socklen_t len = sizeof mode;
    assert(!getsockopt(fd, channel, opt, &mode, &len));
    assert(mode == (peer.family ? IPV6_PMTUDISC_PROBE : IP_PMTUDISC_PROBE));
    struct hs_net_datagram batch[] = {
        {.peer = peer, .segments = 1, .len = 5, .traffic = 0xba},
        {.peer = peer, .segments = 1, .at = 5, .len = 0, .traffic = 0x03},
        {.peer = peer, .segments = 1, .at = 2, .len = 4, .traffic = 0x21},
    };
    struct hs_net_received seen[3] = {0};
    seen[0].packet.len = 100;
    unsigned char space[9] = {0};
    assert(hs_net_udp_send(fd, "abcde", 5, batch, 3) == -EINVAL);
    assert(hs_net_udp_receive(fd, space, sizeof space, 3, seen, 3) == -EAGAIN);
    assert(seen[0].packet.len == 100);
    batch[2].len = 3;
    assert(hs_net_udp_send(fd, "abcde", 5, batch, 3) == 3);
    assert(hs_net_udp_receive(fd, space, 8, 3, seen, 3) == -EINVAL);
    assert(hs_net_udp_receive(fd, space, sizeof space, 3, seen, 3) == 3);
    assert(!memcmp(space, "abc\0\0\0cde", sizeof space));
    for (unsigned i = 0; i < 3; ++i) {
        assert(seen[i].packet.len == batch[i].len && seen[i].packet.at == i * 3);
        assert(!memcmp(&peer, &seen[i].packet.peer, sizeof peer));
        assert(seen[i].packet.traffic == batch[i].traffic);
        assert(!seen[i].discarded && !seen[i].stride && !seen[i].stamp.sw_sec);
    }
    assert(!hs_net_stamp_mode(fd, SOF_TIMESTAMPING_RX_SOFTWARE | SOF_TIMESTAMPING_SOFTWARE));
    assert(hs_net_udp_send(fd, "abcde", 5, batch, 1) == 1);
    assert(hs_net_udp_receive(fd, NULL, 0, 0, seen, 1) == 1);
    assert(seen[0].packet.len == 5 && seen[0].stamp.sw_sec > 0);
    assert(!hs_net_udp_setup(fd, peer.family, 1));
    struct hs_net_datagram train[] = {
        {.peer = peer, .segments = 3, .at = 1, .len = 3, .traffic = 2},
        {.peer = peer, .at = 0, .len = 3, .traffic = 2},
        {.peer = peer, .at = 4, .len = 1, .traffic = 2},
    };
    assert(hs_net_udp_send(fd, "abcde", 5, train, 3) == 3);
    assert(hs_net_udp_receive(fd, space, sizeof space, 9, seen, 1) == 1);
    assert(!seen[0].discarded && seen[0].stride == 3 && seen[0].packet.len == 7);
    assert(!memcmp(space, "bcdabce", 7) && seen[0].stamp.sw_sec > 0);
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
    datagrams(udp, datagram);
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
    options(accepted);
    stamped(peer, accepted);
    close(accepted);
    close(peer);
    close(udp);
    close(listener);
}

static void unix_endpoints(void) {
    char dir[] = "/tmp/hirsel-net-XXXXXX";
    assert(mkdtemp(dir));
    int root = open(dir, O_PATH | O_DIRECTORY | O_CLOEXEC);
    assert(root >= 0 && !mkdirat(root, "sub", 0700));
    assert(!symlinkat("sub", root, "alias"));
    assert(hs_net_unix_parent(root, "alias/x", 7) == -EACCES);
    assert(hs_net_unix_parent(root, "../x", 4) == -EACCES);
    assert(hs_net_unix_parent(root, "/x", 2) == -EACCES);
    assert(hs_net_unix_parent(root, "sub/./x", 7) == -EACCES);
    assert(hs_net_unix_parent(root, "sub//x", 6) == -EACCES);
    assert(hs_net_unix_parent(root, "sub/x\0y", 7) == -EACCES);
    int parent = hs_net_unix_parent(root, "sub/service", 11);
    assert(parent >= 0 && fcntl(parent, F_GETFD) == FD_CLOEXEC);
    assert(!renameat(root, "sub", root, "moved"));
    assert(!mkdirat(root, "sub", 0700));
    int server = hs_net_unix_stream(), client = hs_net_unix_stream();
    assert(server >= 0 && client >= 0);
    assert(!symlinkat("outside", parent, "slot"));
    assert(hs_net_unix_bind(server, parent, "slot", 4) == -EADDRINUSE);
    assert(faccessat(parent, "outside", F_OK, 0) < 0 && errno == ENOENT);
    assert(hs_net_unix_pin(parent, "slot", 4) == -EACCES);
    assert(hs_net_unix_bind(server, parent, "../other", 8) == -EACCES);
    assert(!hs_net_unix_bind(server, parent, "service", 7));
    assert(faccessat(root, "sub/service", F_OK, 0) < 0 && errno == ENOENT);
    assert(!hs_net_listen(server, 2));
    int target = hs_net_unix_pin(parent, "service", 7);
    assert(target >= 0 && fcntl(target, F_GETFD) == FD_CLOEXEC);
    assert(!renameat(parent, "service", parent, "first"));
    int other = hs_net_unix_stream();
    assert(other >= 0 && !hs_net_unix_bind(other, parent, "service", 7));
    assert(!hs_net_listen(other, 2));
    assert(!hs_net_unix_connect(client, target));
    int peer = hs_net_unix_accept(server);
    assert(peer >= 0 && fcntl(peer, F_GETFD) == FD_CLOEXEC && (fcntl(peer, F_GETFL) & O_NONBLOCK));
    assert(hs_net_unix_accept(other) == -EAGAIN);
    char out[4] = {0};
    assert(hs_net_send_pair(client, "a", 1, "b", 1) == 2);
    assert(hs_net_recv(peer, out, 2) == 2 && !memcmp(out, "ab", 2));
    close(peer);
    close(target);
    close(client);
    close(server);
    close(other);

    int sender = hs_net_unix_datagram(), receiver = hs_net_unix_datagram();
    assert(sender >= 0 && receiver >= 0);
    char max[108];
    memset(max, 'x', sizeof max);
    assert(hs_net_unix_bind(receiver, root, max, 108) == -EACCES);
    assert(!hs_net_unix_bind(receiver, root, max, 107));
    int dest = hs_net_unix_pin(root, max, 107);
    assert(dest >= 0 && (fcntl(sender, F_GETFL) & O_NONBLOCK));
    assert(hs_net_unix_send_to(sender, dest, "hello", 5) == 5);
    assert(hs_net_unix_recv(receiver, out, 2) == 5 && !memcmp(out, "he\0", 3));
    assert(!hs_net_unix_connect(sender, dest));
    assert(!hs_net_send_pair(sender, NULL, 0, NULL, 0));
    assert(!hs_net_unix_recv(receiver, NULL, 0));
    assert(hs_net_unix_send_to(sender, dest, "q", 1) == 1);
    assert(hs_net_unix_recv(receiver, NULL, 0) == 1);
    assert(hs_net_unix_recv(receiver, NULL, 0) == -EAGAIN);
    close(dest);
    close(receiver);
    close(sender);
    max[107] = 0;
    assert(!unlinkat(root, max, 0));
    assert(!unlinkat(parent, "slot", 0));
    assert(!unlinkat(parent, "first", 0));
    assert(!unlinkat(parent, "service", 0));
    close(parent);
    assert(!unlinkat(root, "alias", 0));
    assert(!unlinkat(root, "sub", AT_REMOVEDIR));
    assert(!unlinkat(root, "moved", AT_REMOVEDIR));
    close(root);
    assert(!rmdir(dir));
}

int main(void) {
    alarm(10);
    unix_endpoints();
    loopback(AF_INET);
    loopback(AF_INET6);
    bound_endpoints(0);
    bound_endpoints(1);
}
