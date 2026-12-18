#ifndef HIRSEL_RESOLVER_STREAM_H
#define HIRSEL_RESOLVER_STREAM_H

#if !defined(__linux__) || !(defined(__x86_64__) || defined(__aarch64__)) || !defined(__LP64__)
#error unsupported resolver stream target
#endif

#include <errno.h>
#include <stddef.h>
#include <sys/socket.h>
#include <sys/un.h>

static inline int hs_resolver_validate(int fd) {
    int kind;
    socklen_t size = sizeof kind;
    if (getsockopt(fd, SOL_SOCKET, SO_TYPE, &kind, &size) ||
        size != sizeof kind || kind != SOCK_STREAM)
        return EPROTO;
    struct sockaddr_un address;
    size = sizeof address;
    if (getsockname(fd, (struct sockaddr *)&address, &size) ||
        size != offsetof(struct sockaddr_un, sun_path) || address.sun_family != AF_UNIX)
        return EPROTO;
    size = sizeof address;
    if (getpeername(fd, (struct sockaddr *)&address, &size) ||
        size != offsetof(struct sockaddr_un, sun_path) || address.sun_family != AF_UNIX)
        return EPROTO;
    return 0;
}

// Borrow inputs. Only success transfers ownership of output streams.
#pragma GCC visibility push(hidden)
int hs_resolver_pair(int out[2]);
int hs_resolver_send(int channel, unsigned char service, int stream);
int hs_resolver_receive(int channel, unsigned char *service, int *stream);
int hs_resolver_shutdown(int channel);
#pragma GCC visibility pop
#endif
