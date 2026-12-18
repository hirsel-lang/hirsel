#define _GNU_SOURCE
#include "resolver_stream.h"
#undef NDEBUG
#include <assert.h>
#include <fcntl.h>
#include <string.h>
#include <unistd.h>

static void send_rights(int channel, int fd, int count, int bytes) {
    unsigned char data[2] = {3, 0};
    struct iovec iov = {data, bytes};
    _Alignas(struct cmsghdr) unsigned char control[CMSG_SPACE(8 * sizeof(int))] = {0};
    struct msghdr msg = {.msg_iov = &iov, .msg_iovlen = 1};
    if (count) {
        msg.msg_control = control;
        msg.msg_controllen = CMSG_SPACE(count * sizeof(int));
        struct cmsghdr *header = CMSG_FIRSTHDR(&msg);
        header->cmsg_level = SOL_SOCKET;
        header->cmsg_type = SCM_RIGHTS;
        header->cmsg_len = CMSG_LEN(count * sizeof(int));
        for (int i = 0; i < count; ++i)
            memcpy(CMSG_DATA(header) + i * sizeof fd, &fd, sizeof fd);
    }
    assert(sendmsg(channel, &msg, 0) == bytes);
}

static void refuse(int channel, int error) {
    unsigned char service = 17;
    int stream = -1;
    assert(hs_resolver_receive(channel, &service, &stream) == error);
    assert(service == 17 && stream == -1);
}

static void malformed(int count, int bytes, int credentials, int type) {
    int channel[2], right[2];
    assert(socketpair(AF_UNIX, (bytes == 1 ? SOCK_STREAM : SOCK_SEQPACKET), 0, channel) == 0);
    assert(socketpair(AF_UNIX, type, 0, right) == 0);
    if (credentials)
        assert(setsockopt(channel[1], SOL_SOCKET, SO_PASSCRED, &credentials, sizeof credentials) == 0);
    send_rights(channel[0], right[1], count, bytes);
    close(right[1]);
    refuse(channel[1], EPROTO);
    // Keep the receiver live. A leaked duplicate would prevent EOF.
    char b;
    assert(recv(right[0], &b, 1, MSG_DONTWAIT) == 0);
    close(right[0]);
    close(channel[0]);
    close(channel[1]);
}

int main(void) {
    malformed(0, 1, 0, SOCK_STREAM);
    malformed(1, 0, 0, SOCK_STREAM);
    malformed(1, 2, 0, SOCK_STREAM);
    malformed(2, 1, 0, SOCK_STREAM);
    malformed(8, 1, 0, SOCK_STREAM);
    malformed(1, 1, 1, SOCK_STREAM);
    malformed(1, 1, 0, SOCK_SEQPACKET);

    int channel[2], pair[2], received;
    assert(hs_resolver_pair(channel) == 0);
    assert(hs_resolver_pair(pair) == 0);
    for (int i = 0; i < 2; ++i) {
        assert(fcntl(channel[i], F_GETFD) == FD_CLOEXEC);
        assert(fcntl(pair[i], F_GETFD) == FD_CLOEXEC);
    }
    int named[2];
    assert(hs_resolver_pair(named) == 0);
    struct sockaddr_un address = {.sun_family = AF_UNIX};
    assert(bind(named[0], (struct sockaddr *)&address, offsetof(struct sockaddr_un, sun_path)) == 0);
    for (int i = 0; i < 2; ++i) {
        assert(hs_resolver_send(channel[0], 3, named[i]) == EPROTO);
        send_rights(channel[0], named[i], 1, 1);
        refuse(channel[1], EPROTO);
    }
    close(named[0]);
    close(named[1]);
    int pipefd[2];
    assert(pipe(pipefd) == 0);
    assert(hs_resolver_send(channel[0], 3, pipefd[1]) == EPROTO);
    send_rights(channel[0], pipefd[1], 1, 1);
    refuse(channel[1], EPROTO);
    close(pipefd[1]);
    assert(fcntl(pipefd[0], F_SETFL, O_NONBLOCK) == 0);
    char byte;
    assert(read(pipefd[0], &byte, 1) == 0);
    close(pipefd[0]);

    for (int tag = 0; tag <= 3; ++tag) {
        assert(hs_resolver_send(channel[0], tag, pair[1]) == 0);
        unsigned char service;
        assert(hs_resolver_receive(channel[1], &service, &received) == 0);
        assert(service == tag && fcntl(received, F_GETFD) == FD_CLOEXEC);
        assert(write(received, "!", 1) == 1);
        assert(recv(pair[0], &byte, 1, MSG_DONTWAIT) == 1 && byte == '!');
        close(received);
    }
    assert(hs_resolver_shutdown(channel[0]) == 0);
    refuse(channel[1], EIO);
    assert(hs_resolver_send(channel[0], 1, pair[1]) == EPIPE);
    for (int i = 0; i < 2; ++i) {
        assert(close(channel[i]) == 0);
        assert(close(pair[i]) == 0);
    }
}
