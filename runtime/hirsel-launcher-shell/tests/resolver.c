// Exercise the launcher independently of Direct's client-side checks.
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

static void query(const char *name, int wrong_instance, int denied) {
    const char *instance = getenv("HIRSEL_RESOLVER_INSTANCE");
    assert(instance && strlen(instance) == 32);
    size_t n = strlen(name);
    unsigned char frame[288] = {1, 25 + n, 0};
    for (int i = 0; i < 16; ++i)
        assert(sscanf(instance + i * 2, "%2hhx", frame + 3 + i) == 1);
    frame[3] ^= wrong_instance;
    frame[19] = 1;
    frame[27] = n;
    memcpy(frame + 28, name, n);
    int pair[2];
    assert(socketpair(AF_UNIX, SOCK_STREAM, 0, pair) == 0);
    struct iovec tag = {frame, 1};
    unsigned char control[CMSG_SPACE(sizeof(int))] = {0};
    struct msghdr msg = {.msg_iov = &tag, .msg_iovlen = 1,
                         .msg_control = control, .msg_controllen = sizeof control};
    struct cmsghdr *right = CMSG_FIRSTHDR(&msg);
    right->cmsg_level = SOL_SOCKET;
    right->cmsg_type = SCM_RIGHTS;
    right->cmsg_len = CMSG_LEN(sizeof(int));
    memcpy(CMSG_DATA(right), &pair[1], sizeof(int));
    assert(sendmsg(4, &msg, 0) == 1);
    close(pair[1]);
    assert(write(4, frame + 1, n + 27) == (ssize_t)(n + 27));
    unsigned char reply[20];
    ssize_t got = recv(pair[0], reply, sizeof reply, MSG_WAITALL);
    if (denied) {
        assert(got == 1 && reply[0] == 2);
    } else {
        assert(got >= 3 && reply[0] == 0 && reply[got-1] == 0);
        assert((got == 7 && reply[1] == 4 && reply[2] == 127) ||
               (got == 19 && reply[1] == 6 && !memcmp(reply+2, (uint8_t[16]){[15]=1}, 16)));
    }
    close(pair[0]);
}

int main(void) {
    query("localhost", 1, 1);
    query("other.invalid", 0, 1);
    query("LocalHost", 0, 0);
    puts("resolver ceiling enforced");
}
