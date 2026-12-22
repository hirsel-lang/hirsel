// Exercise the launcher independently of Direct's client-side checks.
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

static void ask(unsigned char *frame, int wrong_instance, int denied) {
    const char *instance = getenv("HIRSEL_RESOLVER_INSTANCE");
    assert(instance && strlen(instance) == 32);
    for (int i = 0; i < 16; ++i)
        assert(sscanf(instance + i * 2, "%2hhx", frame + 3 + i) == 1);
    frame[3] ^= wrong_instance;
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
    assert(write(4, frame + 1, frame[1] + 2) == frame[1] + 2);
    unsigned char reply[37];
    ssize_t got = recv(pair[0], reply, sizeof reply, MSG_WAITALL);
    if (denied) {
        assert(got == 1 && reply[0] == 2);
    } else {
        assert(got >= 3 && reply[0] == 0 && reply[got-1] == 0);
        for (ssize_t at = 1; at < got - 1; at += reply[at] == 4 ? 5 : 17)
            assert((reply[at] == 4 && reply[at + 1] == 127) ||
                   (reply[at] == 6 && !memcmp(reply + at + 1, (uint8_t[16]){[15]=1}, 16)));
    }
    close(pair[0]);
}

static void query(const char *name, int wrong_instance, int denied) {
    size_t n = strlen(name);
    unsigned char frame[288] = {1, 25 + n, 0};
    frame[19] = 1;
    frame[27] = n;
    memcpy(frame + 28, name, n);
    ask(frame, wrong_instance, denied);
}

static void credential(const char *digest, int wrong_instance, int denied) {
    unsigned char frame[51] = {2, 48, 0};
    assert(strlen(digest) == 64);
    for (int i = 0; i < 32; ++i)
        assert(sscanf(digest + i * 2, "%2hhx", frame + 19 + i) == 1);
    ask(frame, wrong_instance, denied);
}

int main(int argc, char **argv) {
    if (argc == 2) {
        char other[65];
        assert(strlen(argv[1]) == 64);
        strcpy(other, argv[1]);
        other[63] = other[63] == '0' ? '1' : '0';
        query("localhost", 0, 1);
        credential(argv[1], 1, 1);
        credential(other, 0, 1);
        credential(argv[1], 0, 0);
        puts("credential ceiling enforced");
        return 0;
    }
    query("localhost", 1, 1);
    query("other.invalid", 0, 1);
    query("LocalHost", 0, 0);
    puts("resolver ceiling enforced");
}
