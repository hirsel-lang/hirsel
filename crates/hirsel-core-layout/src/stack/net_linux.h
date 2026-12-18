#ifndef HIRSEL_NET_LINUX_H
#define HIRSEL_NET_LINUX_H

#if !defined(__linux__) || (!defined(__x86_64__) && !defined(__aarch64__)) || !defined(__LP64__)
#error unsupported network target
#endif

#include <stdint.h>
#include <sys/epoll.h>

#include "net_posix.h"

#pragma GCC visibility push(hidden)
int64_t hs_net_stamp_mode(int fd, uint32_t flags);
int64_t hs_net_recv_stamped(int fd, void *out, uint64_t room, struct hs_net_stamp *stamp);
int64_t hs_net_send_stamped(int fd, const void *a, uint64_t an, const void *b, uint64_t bn,
                            uint32_t flags);
int64_t hs_net_tx_event(int fd, struct hs_net_stamp *stamp);

int64_t hs_net_unix_pin(int parent, const void *leaf, uint64_t len);
int64_t hs_net_unix_connect(int fd, int target);
int64_t hs_net_unix_send_to(int fd, int target, const void *data, uint64_t len);

int64_t hs_net_poll(int ep, struct epoll_event *out, int capacity, int timeout_ms);
#pragma GCC visibility pop
#endif
