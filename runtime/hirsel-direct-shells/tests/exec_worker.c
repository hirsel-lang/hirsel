#define _DEFAULT_SOURCE
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/resource.h>
#include <termios.h>
#include <unistd.h>

static void send_all(int fd, const char *p, size_t n) {
    while (n) {
        ssize_t sent = write(fd, p, n);
        assert(sent > 0);
        n -= sent;
        p += sent;
    }
}

static void report_size(void) {
    struct winsize w;
    assert(!ioctl(0,TIOCGWINSZ,&w));
    assert(dprintf(2,"%d %d\n",w.ws_col,w.ws_row) > 0);
}

// Report the size at the start and at each SIGWINCH, one of them before each line, and end
// at the EOF character with a descendant that outlives this leader.
static int terminal(void) {
    for (int i = 0; i < 3; ++i) assert(isatty(i));
    int own = open("/dev/tty",O_RDWR);
    assert(own >= 0 && !close(own));
    assert(tcgetsid(0) == getpid() && tcgetpgrp(0) == getpid());
    sigset_t set;
    sigemptyset(&set);
    sigaddset(&set,SIGWINCH);
    assert(!sigprocmask(SIG_BLOCK,&set,NULL));
    report_size();
    char line[64];
    for (;;) {
        int sig;
        assert(!sigwait(&set,&sig) && sig == SIGWINCH);
        report_size();
        ssize_t n = read(0,line,sizeof line);
        assert(n >= 0);
        if (!n) break;
        send_all(1,line,n);
    }
    assert(signal(SIGHUP,SIG_IGN) != SIG_ERR);
    int done[2];
    assert(!pipe(done));
    pid_t child = fork();
    assert(child >= 0);
    if (child) return 17;
    assert(!close(done[1]));
    char eof;
    assert(read(done[0], &eof, 1) == 0 && !close(done[0]));
    send_all(1,"L",1);
    for (;;) pause();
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
    struct sigaction sa;
    assert(!sigaction(SIGINT, NULL, &sa) && sa.sa_handler == SIG_DFL);
    assert(!sigaction(SIGPIPE, NULL, &sa) && sa.sa_handler == SIG_DFL);
    if (!strcmp(argv[1], "exit")) return 37;
    if (!strcmp(argv[1], "terminal")) return terminal();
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
