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
        int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_NONBLOCK, 0);
        assert(fd >= 3 && !bind(fd, (void *)&a, sizeof a) && !listen(fd, 32));
        char number[32];
        snprintf(number, sizeof number, "%d", fd);
        assert(!setenv("PACK_HOST_LISTENER_FD", number, 1));
        execvp(argv[1], argv + 1);
        abort();
    }
    int clients[16];
    for (int i = 0; i < 16; i++) {
        clients[i] = socket(AF_UNIX, SOCK_STREAM, 0);
        assert(clients[i] >= 0 && !connect(clients[i], (void *)&a, sizeof a));
        assert(write(clients[i], "call web 40\n", 12) == 12);
    }
    puts("queued");
    fflush(stdout);
    for (int i = 0; i < 16; i++) {
        char answer[7];
        assert(recv(clients[i], answer, 7, MSG_WAITALL) == 7 && !memcmp(answer, "web 42\n", 7));
        close(clients[i]);
    }
}
