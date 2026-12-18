#ifndef HIRSEL_NET_LINUX_H
#define HIRSEL_NET_LINUX_H

#if !defined(__linux__) || !defined(__x86_64__) || !defined(__LP64__)
#error unsupported network target
#endif

#include <stdint.h>
#include <sys/epoll.h>

// Only constructors transfer ownership. All other arguments are borrowed
// for one call. Failures are negative errno, including interrupted waits.
#pragma GCC visibility push(hidden)
int64_t hs_net_tcp4(void);
int64_t hs_net_tcp6(void);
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

int64_t hs_net_udp4(void);
int64_t hs_net_udp6(void);
int64_t hs_net_reuse_address(int fd);
int64_t hs_net_bind4(int fd, uint32_t ip, uint16_t port);
int64_t hs_net_bind6(int fd, uint64_t hi, uint64_t lo, uint16_t port);
int64_t hs_net_listen(int fd, uint16_t backlog);
int64_t hs_net_accept(int fd, struct hs_net_address *out);
int64_t hs_net_local_address(int fd, struct hs_net_address *out);
int64_t hs_net_peer_address(int fd, struct hs_net_address *out);

struct hs_net_stamp {
    int64_t sw_sec, sw_nsec, hw_sec, hw_nsec;
    uint32_t seq, stage;
};

int64_t hs_net_stamp_mode(int fd, uint32_t flags);
int64_t hs_net_recv_stamped(int fd, void *out, uint64_t room, struct hs_net_stamp *stamp);
int64_t hs_net_send_stamped(int fd, const void *a, uint64_t an, const void *b, uint64_t bn,
                            uint32_t flags);
int64_t hs_net_tx_event(int fd, struct hs_net_stamp *stamp);

int64_t hs_net_unix_stream(void);
int64_t hs_net_unix_datagram(void);
int64_t hs_net_unix_parent(int root, const void *path, uint64_t len);
int64_t hs_net_unix_pin(int parent, const void *leaf, uint64_t len);
int64_t hs_net_unix_bind(int fd, int parent, const void *leaf, uint64_t len);
int64_t hs_net_unix_connect(int fd, int target);
int64_t hs_net_unix_accept(int fd);
int64_t hs_net_unix_send_to(int fd, int target, const void *data, uint64_t len);
int64_t hs_net_unix_recv(int fd, void *out, uint64_t room);

int64_t hs_net_poller(void);
int64_t hs_net_watch(int ep, int fd, uint64_t tag);
int64_t hs_net_forget(int ep, int fd);
int64_t hs_net_poll(int ep, struct epoll_event *out, int capacity, int timeout_ms);
#pragma GCC visibility pop
#endif
