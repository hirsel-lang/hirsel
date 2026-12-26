// Included by probes that check the runtime returned a mapping. A sanitizer, libc or another
// thread may map its own pages at an address the runtime has just unmapped, so an address being
// mapped again is no leak. A probe marks the page while it holds it: the mark lives in the
// kernel's mapping, survives a discard, and goes with the unmap.
#include <assert.h>
#include <errno.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

static uintptr_t held_page(const void *p) {
    return (uintptr_t)p & ~((uintptr_t)sysconf(_SC_PAGESIZE) - 1);
}

static void mark_held(const void *p) {
    assert(!madvise((void *)held_page(p), 1, MADV_DONTDUMP));
}

// Whether the mapping that held a marked page is still there.
static bool still_held(const void *p) {
    unsigned char vec;
    uintptr_t page = held_page(p);
    if (mincore((void *)page, 1, &vec) == -1 && errno == ENOMEM) return false;
    FILE *maps = fopen("/proc/self/smaps", "r");
    assert(maps);
    char line[512];
    unsigned long from, to;
    bool inside = false, held = false;
    while (fgets(line, sizeof line, maps)) {
        if (sscanf(line, "%lx-%lx ", &from, &to) == 2) inside = page >= from && page < to;
        else if (inside && !strncmp(line, "VmFlags:", 8)) {
            held = strstr(line, " dd") != NULL;
            break;
        }
    }
    assert(!fclose(maps));
    return held;
}
