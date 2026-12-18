#define _GNU_SOURCE
#undef NDEBUG
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdint.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <unistd.h>

struct hs_spawn_plan {
    int fds[5], parent;
    uint32_t options;
    int failure;
    const char *program;
    const char *const *argv, *const *envp;
};
extern int hs_spawn(const struct hs_spawn_plan *, int *);

static int pin(int fd) {
    int copy = fcntl(fd, F_DUPFD_CLOEXEC, 10);
    assert(copy >= 10);
    assert(close(fd) == 0);
    return copy;
}

static void launch(const char *image, int source, int report_at, int failure) {
    int pair[2], report[2];
    assert(socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, pair) == 0);
    int peer = pin(pair[0]), endpoint = pin(pair[1]);
    assert(pipe2(report, O_CLOEXEC) == 0);
    int reader = pin(report[0]), writer = pin(report[1]);
    int cwd = pin(open(".", O_DIRECTORY | O_CLOEXEC));
    int null = pin(open("/dev/null", O_RDWR | O_CLOEXEC));
    assert(dup3(null, 128, 0) == 128);
    if (source >= 0) assert(dup3(endpoint, source, O_CLOEXEC) == source);
    assert(dup3(writer, report_at, O_CLOEXEC) == report_at);
    assert(close(writer) == 0);
    const char *argv[] = {image, source >= 0 ? "broker" : "plain", NULL};
    const char *envp[] = {NULL};
    struct hs_spawn_plan plan = {
        {report_at, cwd, null, null, null}, getpid(),
        ((uint32_t)(source + 1) << 1) | (failure == 6), failure, image, argv, envp
    };
    int pidfd = -1;
    int pid = hs_spawn(&plan, &pidfd);
    assert(pid > 0 && pidfd >= 0);
    assert(fcntl(report_at, F_GETFD) == FD_CLOEXEC);
    assert(close(report_at) == 0);
    if (source >= 0) {
        assert(fcntl(source, F_GETFD) == FD_CLOEXEC);
        assert(close(source) == 0);
    }
    assert(close(endpoint) == 0 && close(null) == 0 && close(cwd) == 0 && close(128) == 0);
    int message[2];
    ssize_t n = read(reader, message, sizeof message);
    if (failure) {
        assert(n == sizeof message && message[0] == failure && message[1] == EIO);
    } else {
        assert(n == 0);
    }
    assert(close(reader) == 0);
    siginfo_t status = {0};
    assert(waitid(P_PIDFD, pidfd, &status, WEXITED) == 0);
    assert(status.si_pid == pid && status.si_code == CLD_EXITED && status.si_status == (failure ? 127 : 0));
    assert(close(pidfd) == 0);
    char c;
    if (source >= 0 && !failure) assert(read(peer, &c, 1) == 1 && c == 'R');
    assert(read(peer, &c, 1) == 0);
    assert(close(peer) == 0);
}

int main(int argc, char **argv) {
    if (argc == 2) {
        for (int i = 3; i <= 128; ++i) {
            if (i == 4 && !strcmp(argv[1], "broker")) {
                assert(fcntl(i, F_GETFD) == 0 && write(i, "R", 1) == 1);
            } else {
                assert(fcntl(i, F_GETFD) == -1 && errno == EBADF);
            }
        }
        return 0;
    }
    uint64_t all = UINT64_MAX, previous;
    assert(!syscall(SYS_rt_sigprocmask, SIG_BLOCK, &all, &previous, sizeof all));
    for (int failure = 0; failure <= 6; ++failure) {
        launch(argv[0], 7, 4, failure);
        launch(argv[0], -1, 4, failure);
    }
    launch(argv[0], 4, 3, 0);
    launch(argv[0], 4, 8, 0);
    launch(argv[0], 3, 4, 0);
    assert(!syscall(SYS_rt_sigprocmask, SIG_SETMASK, &previous, NULL, sizeof previous));
}
