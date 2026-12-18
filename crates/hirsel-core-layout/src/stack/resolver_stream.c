#define _GNU_SOURCE
#include "resolver_stream.h"
#include <unistd.h>

int hs_resolver_pair(int out[2]) {
    return socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, out) ? errno : 0;
}

int hs_resolver_send(int channel, unsigned char service, int stream) {
    int error = hs_resolver_validate(stream);
    if (error) return error;
    struct iovec byte = {&service, 1};
    _Alignas(struct cmsghdr) unsigned char control[CMSG_SPACE(sizeof stream)] = {0};
    struct msghdr msg = {
        .msg_iov = &byte, .msg_iovlen = 1,
        .msg_control = control, .msg_controllen = sizeof control,
    };
    struct cmsghdr *header = CMSG_FIRSTHDR(&msg);
    header->cmsg_len = CMSG_LEN(sizeof stream);
    header->cmsg_level = SOL_SOCKET;
    header->cmsg_type = SCM_RIGHTS;
    __builtin_memcpy(CMSG_DATA(header), &stream, sizeof stream);
    ssize_t n;
    do {
        n = sendmsg(channel, &msg, MSG_NOSIGNAL);
    } while (n < 0 && errno == EINTR);
    return n == 1 ? 0 : n < 0 ? errno : EIO;
}

#ifdef __x86_64__
__attribute__((visibility("hidden"))) int hs_receive_right(int channel, unsigned char *byte);
#else
static int hs_receive_right(int channel, unsigned char *byte) {
    struct iovec iov = {byte, 1};
    // CMSG_SPACE would admit a second descriptor in the alignment padding.
    _Alignas(struct cmsghdr) unsigned char control[CMSG_LEN(sizeof(int))] = {0};
    struct msghdr msg = {
        .msg_iov = &iov, .msg_iovlen = 1,
        .msg_control = control, .msg_controllen = sizeof control,
    };
    ssize_t n = recvmsg(channel, &msg, MSG_CMSG_CLOEXEC);
    if (n < 0) return -errno;
    struct cmsghdr *header = CMSG_FIRSTHDR(&msg);
    if (!header || header->cmsg_level != SOL_SOCKET || header->cmsg_type != SCM_RIGHTS ||
        header->cmsg_len != sizeof control)
        return n == 0 && !msg.msg_controllen && !(msg.msg_flags & (MSG_CTRUNC | MSG_TRUNC)) ? -EIO : -EPROTO;
    int fd;
    __builtin_memcpy(&fd, CMSG_DATA(header), sizeof fd);
    if (n != 1 || msg.msg_controllen != sizeof control || (msg.msg_flags & (MSG_CTRUNC | MSG_TRUNC))) {
        close(fd);
        return -EPROTO;
    }
    return fd;
}
#endif

int hs_resolver_receive(int channel, unsigned char *service, int *stream) {
    unsigned char byte;
    int fd;
    do {
        fd = hs_receive_right(channel, &byte);
    } while (fd == -EINTR);
    if (fd < 0) return -fd;
    int error = hs_resolver_validate(fd);
    if (error) {
        close(fd);
        return error;
    }
    *service = byte;
    *stream = fd;
    return 0;
}

int hs_resolver_shutdown(int channel) {
    return shutdown(channel, SHUT_RDWR) ? errno : 0;
}
