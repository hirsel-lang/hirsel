#define _POSIX_C_SOURCE 200809L
#include "hirsel_core_rt.h"
#include <assert.h>
#include <stdlib.h>
#include <sys/resource.h>
#include <unistd.h>

static void cleanup(void) {
    assert(write(STDERR_FILENO, "CLEANUP\n", 8) == 8);
}

int main(void) {
    assert(!atexit(cleanup));
    const struct rlimit denied = {0, 0};
    assert(!setrlimit(RLIMIT_CORE, &denied));
    assert(!setrlimit(RLIMIT_AS, &denied));
    assert(write(STDOUT_FILENO, "entered\n", 8) == 8);
    (void)hirsel_core_context_new(UINT64_MAX);
    return 92;
}
