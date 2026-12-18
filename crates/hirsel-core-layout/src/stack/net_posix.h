#ifndef HIRSEL_NET_POSIX_H
#define HIRSEL_NET_POSIX_H
#include <stdint.h>

// Only constructors transfer ownership. All other arguments are borrowed
// for one call. Failures are negative errno, including interrupted waits.
#pragma GCC visibility push(hidden)
int64_t hs_net_tcp4(void);
int64_t hs_net_tcp6(void);
enum hs_net_option {
    HS_RECV_BYTES, HS_SEND_BYTES, HS_NODELAY, HS_KEEPALIVE, HS_KEEP_INTERVAL,
    HS_KEEP_COUNT, HS_NOTSENT_LOWAT, HS_KEEP_IDLE, HS_QUICK_ACK, HS_USER_TIMEOUT, HS_BUSY_POLL
};
int64_t hs_net_configure(int fd, uint8_t option, uint32_t value);
int64_t hs_net_readback(int fd, uint8_t option);
int64_t hs_net_nodelay(int fd);
int64_t hs_net_v6only(int fd);
int64_t hs_net_connect4(int fd, uint32_t ip, uint16_t port);
int64_t hs_net_connect6(int fd, uint64_t hi, uint64_t lo, uint16_t port);
int64_t hs_net_pending_error(int fd);
int64_t hs_net_peer(int fd);
int64_t hs_net_send_pair(int fd, const void *a, uint64_t an, const void *b, uint64_t bn);
int64_t hs_net_recv(int fd, void *out, uint64_t room);
int64_t hs_net_shutdown_write(int fd);
struct hs_net_address {
    uint64_t hi, lo;
    uint16_t port;
    uint8_t family;
    uint8_t reserved[5];
};

struct hs_net_stamp {
    int64_t sw_sec, sw_nsec, hw_sec, hw_nsec;
    uint32_t seq, stage;
};

struct hs_net_datagram {
    struct hs_net_address peer;
    uint64_t at;
    uint32_t len;
    uint8_t traffic, segments;
    uint8_t reserved[2];
};

struct hs_net_received {
    struct hs_net_datagram packet;
    struct hs_net_stamp stamp;
    uint32_t stride, discarded;
};

int64_t hs_net_udp_setup(int fd, uint8_t v6, uint8_t coalesce);
int64_t hs_net_udp_send(int fd, const void *data, uint64_t len, const struct hs_net_datagram *packets,
                        uint32_t count);
int64_t hs_net_udp_receive(int fd, void *data, uint64_t room, uint32_t stride,
                           struct hs_net_received *packets, uint32_t count);

int64_t hs_net_udp4(void);
int64_t hs_net_udp6(void);
int64_t hs_net_reuse_address(int fd);
int64_t hs_net_bind4(int fd, uint32_t ip, uint16_t port);
int64_t hs_net_bind6(int fd, uint64_t hi, uint64_t lo, uint16_t port);
int64_t hs_net_listen(int fd, uint16_t backlog);
int64_t hs_net_accept(int fd, struct hs_net_address *out);
int64_t hs_net_local_address(int fd, struct hs_net_address *out);
int64_t hs_net_peer_address(int fd, struct hs_net_address *out);

int64_t hs_net_unix_stream(void);
int64_t hs_net_unix_datagram(void);
int64_t hs_net_unix_parent(int root, const void *path, uint64_t len);
int64_t hs_net_unix_bind(int fd, int parent, const void *leaf, uint64_t len);
int64_t hs_net_unix_accept(int fd);
int64_t hs_net_unix_recv(int fd, void *out, uint64_t room);
int64_t hs_net_poller(void);
int64_t hs_net_watch(int ep, int fd, uint64_t tag);
int64_t hs_net_forget(int ep, int fd);
#pragma GCC visibility pop
#endif
