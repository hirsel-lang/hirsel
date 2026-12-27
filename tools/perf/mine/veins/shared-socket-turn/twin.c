#define _GNU_SOURCE
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <arpa/inet.h>
#include <sys/epoll.h>
#include <sys/socket.h>
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    socklen_t z = sizeof a;
    int l = socket(AF_INET, SOCK_STREAM, 0), c = socket(AF_INET, SOCK_STREAM, 0), e = epoll_create1(0);
    if (bind(l, (void *)&a, z) || listen(l, 1) || getsockname(l, (void *)&a, &z)) return 1;
    if (connect(c, (void *)&a, z)) return 1;
    int s = accept4(l, 0, 0, SOCK_NONBLOCK);
    struct epoll_event ev = {.events = EPOLLIN | EPOLLET};
    if (epoll_ctl(e, EPOLL_CTL_ADD, s, &ev)) return 1;
    for (uint64_t i = 0; i < n; i++) {
        uint8_t b = sum ^ i, p[64];
        if (send(c, &b, 1, 0) != 1 || epoll_wait(e, &ev, 1, -1) != 1) return 1;
        if (recv(s, p, 64, 0) != 1 || recv(s, p + 1, 63, 0) != -1) return 1;
        if (send(s, p, 1, 0) != 1 || recv(c, p, 64, 0) != 1) return 1;
        sum = sum * 31 + p[0];
    }
    printf("%lu\n", sum);
}
