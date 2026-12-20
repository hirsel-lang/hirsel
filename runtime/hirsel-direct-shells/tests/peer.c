// Connect two independent Hirsel processes. Forward the public test identity
// before handing the socket to the client. No traffic secrets cross this boundary.
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>

static void transfer(int fd, void *p, size_t n, int send_bytes) {
    unsigned char *b = p;
    while (n) {
        ssize_t r = send_bytes ? write(fd, b, n) : read(fd, b, n);
        assert(r > 0);
        n -= (size_t)r;
        b += r;
    }
}

static pid_t start(const char *endpoint, int fd, int other, int server, int hybrid) {
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        close(other);
        assert(dup2(fd, 0) == 0 && dup2(fd, 1) == 1);
        close(fd);
        execl(endpoint, endpoint, (char *)NULL);
        _exit(127);
    }
    unsigned char mode[] = {server, hybrid};
    transfer(other, mode, sizeof mode, 1);
    return pid;
}

int main(int argc, char **argv) {
    assert(argc == 2);
    for (int hybrid = 0; hybrid <= 1; ++hybrid) {
        int pair[2], status;
        assert(socketpair(AF_UNIX, SOCK_STREAM, 0, pair) == 0);
        pid_t server = start(argv[1], pair[0], pair[1], 1, hybrid);
        uint16_t len;
        unsigned char cert[241];
        transfer(pair[1], &len, 2, 0);
        assert(len == sizeof cert);
        transfer(pair[1], cert, len, 0);
        pid_t client = start(argv[1], pair[1], pair[0], 0, hybrid);
        transfer(pair[0], &len, 2, 1);
        transfer(pair[0], cert, len, 1);
        transfer(pair[0], cert + 109, 32, 1);
        close(pair[0]);
        close(pair[1]);
        assert(waitpid(client, &status, 0) == client && status == 0);
        assert(waitpid(server, &status, 0) == server && status == 0);
        printf("Hirsel client and server TLS 1.3 %s, h2, records and close passed\n",
               hybrid ? "X25519MLKEM768" : "X25519");
    }
}
