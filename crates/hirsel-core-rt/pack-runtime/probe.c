#define _GNU_SOURCE
#include <assert.h>
#include <fcntl.h>
#include <signal.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <unistd.h>
#include "native.h"

int main(int argc, char **argv) {
    assert(argc == 2 && !strcmp(argv[0], "worker"));
    assert(getenv("PACK") && !strcmp(getenv("PACK"), "yes"));
    assert(getpid() == getpgrp() && getpid() == getsid(0));
    int sig = 0;
    assert(!prctl(PR_GET_PDEATHSIG, &sig) && sig == SIGKILL);
    assert(!hpr_harden(0, 0) && prctl(PR_GET_DUMPABLE) == 0);
    struct rlimit r;
    assert(!getrlimit(RLIMIT_CORE, &r) && !r.rlim_max);
    assert(!getrlimit(RLIMIT_NOFILE, &r) && r.rlim_cur == 32 && r.rlim_max == 32);
    assert(!getrlimit(RLIMIT_DATA, &r) && r.rlim_cur == (64 << 20));
    assert(!access("probe.c", R_OK));
    assert(fcntl(0, F_GETFD) < 0 && fcntl(1, F_GETFD) < 0);
    for (int i = 4; i < 32; i++) assert(fcntl(i, F_GETFD) < 0);
    assert(write(3, "ok", 2) == 2);
    if (!strcmp(argv[1], "held")) for (;;) pause();
    return 17;
}
