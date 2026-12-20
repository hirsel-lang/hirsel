#ifndef HIRSEL_NET_DARWIN_H
#define HIRSEL_NET_DARWIN_H
#include <TargetConditionals.h>
#if !defined(__APPLE__) || !TARGET_OS_OSX || !defined(__aarch64__) || !defined(__LP64__)
#error unsupported network target
#endif
#include "net_posix.h"
#include <sys/event.h>

struct hs_net_target {
    uint64_t dev, ino;
    char name[104];
};
#pragma GCC visibility push(hidden)
int64_t hs_net_unix_pin(int parent, const void *leaf, uint64_t len, struct hs_net_target *out);
int64_t hs_net_unix_connect(int fd, int parent, const struct hs_net_target *target);
int64_t hs_net_unix_send_to(int fd, int parent, const struct hs_net_target *target,
                            const void *data, uint64_t len);
int64_t hs_net_poll(int ep, struct kevent *out, int capacity, int timeout_ms);
#pragma GCC visibility pop
#endif
