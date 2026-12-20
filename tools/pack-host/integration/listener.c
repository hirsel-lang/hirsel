#define _GNU_SOURCE
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

int main(int argc, char **argv) {
    struct sockaddr_un a = {.sun_family=AF_UNIX, .sun_path="places.sock"};
    if (argc > 1) {
        struct sockaddr_un channel = {.sun_family=AF_UNIX, .sun_path="listener.sock"};
        int sock = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
        assert(sock >= 3);
        char byte = 0;
        struct iovec io = {&byte, 1};
        union { struct cmsghdr align; char data[CMSG_SPACE(sizeof(int))]; } buf = {0};
        struct msghdr msg = {.msg_iov=&io, .msg_iovlen=1,
                              .msg_control=buf.data, .msg_controllen=sizeof buf.data};
        struct cmsghdr *c = CMSG_FIRSTHDR(&msg);
        int fd;
        if (!strcmp(argv[1], "hold")) {
            fd = socket(AF_UNIX, SOCK_STREAM | SOCK_NONBLOCK, 0);
            assert(fd >= 3 && !bind(fd, (void *)&a, sizeof a) && !listen(fd, 32));
            assert(!bind(sock, (void *)&channel, sizeof channel) && !listen(sock, 1));
            c->cmsg_level = SOL_SOCKET;
            c->cmsg_type = SCM_RIGHTS;
            c->cmsg_len = CMSG_LEN(sizeof fd);
            memcpy(CMSG_DATA(c), &fd, sizeof fd);
            puts("ready");
            fflush(stdout);
            for (;;) {
                int client = accept(sock, NULL, NULL);
                assert(client >= 0 && read(client, &byte, 1) == 1);
                if (!byte) return 0;
                assert(sendmsg(client, &msg, 0) == 1);
                close(client);
            }
        }
        assert(!connect(sock, (void *)&channel, sizeof channel));
        byte = strcmp(argv[1], "release") != 0;
        assert(write(sock, &byte, 1) == 1);
        if (!byte) return 0;
        assert(recvmsg(sock, &msg, 0) == 1 && !(msg.msg_flags & MSG_CTRUNC));
        assert(c->cmsg_level == SOL_SOCKET && c->cmsg_type == SCM_RIGHTS &&
               c->cmsg_len == CMSG_LEN(sizeof fd));
        memcpy(&fd, CMSG_DATA(c), sizeof fd);
        char number[32];
        snprintf(number, sizeof number, "%d", fd);
        assert(!setenv("PACK_HOST_LISTENER_FD", number, 1));
        execv(argv[1], argv + 1);
        abort();
    }
    int clients[16];
    for (int i = 0; i < 16; i++) {
        clients[i] = socket(AF_UNIX, SOCK_STREAM, 0);
        assert(clients[i] >= 0 && !connect(clients[i], (void *)&a, sizeof a));
        assert(write(clients[i], "call web 40\n", 12) == 12);
    }
    puts("ready");
    fflush(stdout);
    for (int i = 0; i < 16; i++) {
        char answer[7];
        assert(recv(clients[i], answer, 7, MSG_WAITALL) == 7 && !memcmp(answer, "web 42\n", 7));
        close(clients[i]);
    }
}
