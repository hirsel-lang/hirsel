#define _POSIX_C_SOURCE 200809L
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <string.h>
#include <sys/resource.h>
#include <unistd.h>

static void send_all(int fd, const char *p, size_t n) {
    while (n) {
        ssize_t sent = write(fd, p, n);
        assert(sent > 0);
        n -= sent;
        p += sent;
    }
}

int main(int argc, char **argv, char **envp) {
    assert(!strcmp(argv[0],"worker"));
    assert(!strcmp(envp[0],"INPUT=granted") && !strcmp(envp[1],"LANG=C") && !envp[2]);
    char cwd[4096];
    assert(getcwd(cwd,sizeof cwd) && !strcmp(strrchr(cwd,'/'),"/files"));
    assert(argc == 2 && getsid(0) == getpid() && getpgrp() == getpid());
    for (int i = 3; i < 32; ++i) assert(fcntl(i, F_GETFD) == -1 && errno == EBADF);
    struct rlimit files;
    assert(!getrlimit(RLIMIT_NOFILE, &files) && files.rlim_cur == 200);
    if (!strcmp(argv[1], "exit")) return 37;
    if (!strcmp(argv[1], "group")) {
        sigset_t set;
        sigemptyset(&set);
        sigaddset(&set, SIGTERM);
        assert(!sigprocmask(SIG_BLOCK, &set, NULL));
        pid_t child = fork();
        assert(child >= 0);
        if (child) {
            send_all(1, (const char *)&child, sizeof child);
            return 41;
        }
        int sig;
        assert(!sigwait(&set,&sig) && sig == SIGTERM);
        send_all(1,"T",1);
        for (;;) pause();
    }
    assert(!strcmp(argv[1], "echo"));
    char b[4096];
    for (;;) {
        ssize_t n = read(0, b, sizeof b);
        assert(n >= 0);
        if (!n) break;
        send_all(1, b, n);
        send_all(2, b, n);
    }
    return 17;
}
