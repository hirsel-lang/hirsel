#include <assert.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

__attribute__((section(".hirsel_launch"), used))
static const unsigned long place = 0;

int main(int argc, char **argv) {
    if (argc == 2) {
        struct sockaddr_un a = {.sun_family=AF_UNIX};
        assert(strlen(argv[1]) < sizeof a.sun_path);
        strcpy(a.sun_path, argv[1]);
        int fd = socket(AF_UNIX, SOCK_STREAM, 0);
        assert(fd >= 0 && !bind(fd, (void *)&a, sizeof a));
        close(fd);
        return 0;
    }
    assert(write(1, "ready\n", 6) == 6);
    for (;;) pause();
}
