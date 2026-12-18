#define _GNU_SOURCE
#undef NDEBUG
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <sys/socket.h>
#include <unistd.h>

extern int hs_resolver_take(int *owned);

static void receive(void) {
    int owned = -1;
    assert(fcntl(4, F_GETFD) == 0);
    assert(hs_resolver_take(&owned) == 0 && owned == 4);
    assert(fcntl(4, F_GETFD) == FD_CLOEXEC);
    int duplicate = -1;
    assert(hs_resolver_take(&duplicate) == EBADF && duplicate == -1);
    assert(write(owned, "R", 1) == 1);
    assert(close(owned) == 0);
}

static void refuse(int fd) {
    assert(fd >= 0);
    if (fd != 4) {
        assert(dup2(fd, 4) == 4);
        assert(close(fd) == 0);
    }
    int out = -1;
    assert(hs_resolver_take(&out) == EPROTO && out == -1);
    assert(fcntl(4, F_GETFD) == -1 && errno == EBADF);
}

int main(void) {
    close(4);
    int streams[2];
    assert(socketpair(AF_UNIX, SOCK_STREAM, 0, streams) == 0);
    int peer = fcntl(streams[0], F_DUPFD_CLOEXEC, 5);
    assert(peer >= 5 && close(streams[0]) == 0);
    if (streams[1] != 4) {
        assert(dup2(streams[1], 4) == 4);
        assert(close(streams[1]) == 0);
    }
    receive();
    char c;
    assert(read(peer, &c, 1) == 1 && c == 'R');
    assert(read(peer, &c, 1) == 0);
    assert(close(peer) == 0);
    int out = -1;
    assert(hs_resolver_take(&out) == EBADF && out == -1);
    refuse(open("/dev/null", O_RDONLY));
    refuse(socket(AF_UNIX, SOCK_STREAM, 0));
    refuse(socket(AF_INET, SOCK_STREAM, 0));
    int pair[2];
    assert(socketpair(AF_UNIX, SOCK_DGRAM, 0, pair) == 0);
    refuse(pair[1]);
    if (pair[0] != 4) assert(close(pair[0]) == 0);
}
