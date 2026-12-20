#include "hirsel_rt.h"
#include <inttypes.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>

enum { WALL_MS = 10, MONO_NS = 11 };
static uint64_t clocks[16];
static size_t count;
static int trace_pack_reads;

hirsel_outcome __real_hirsel_core_provide_clock(void *, uint64_t, uint64_t, uint64_t);
hirsel_outcome __real_hirsel_core_host_clock(void *, uint8_t, uint64_t, uint64_t, uint8_t, uint64_t);
hirsel_outcome __real_hirsel_core_host_sleep_until(void *, uint64_t, uint64_t, uint64_t);

hirsel_outcome __wrap_hirsel_core_provide_clock(
    void *context, uint64_t mono, uint64_t wall, uint64_t site) {
    hirsel_outcome result = __real_hirsel_core_provide_clock(context, mono, wall, site);
    if (result.status == 0) {
        if (count == sizeof(clocks) / sizeof(clocks[0])) abort();
        fprintf(stderr, "provided %zu %" PRIu64 "\n", count, wall);
        clocks[count++] = result.value;
        if (mono == 37470) trace_pack_reads = 1;
    }
    return result;
}

hirsel_outcome __wrap_hirsel_core_host_clock(
    void *context, uint8_t op, uint64_t handle,
    uint64_t operand, uint8_t mode, uint64_t site) {
    hirsel_outcome result = __real_hirsel_core_host_clock(context, op, handle, operand, mode, site);
    if (op == WALL_MS || op == MONO_NS) {
        for (size_t clock = 0; clock < count; ++clock) {
            if (clocks[clock] == handle) {
                fprintf(stderr, "%s %zu %" PRIu64 "\n", op == WALL_MS ? "wall" : "mono", clock, result.value);
            }
        }
    }
    return result;
}

hirsel_outcome __wrap_hirsel_core_host_sleep_until(
    void *context, uint64_t handle, uint64_t due, uint64_t site) {
    for (size_t clock = 0; clock < count; ++clock) {
        if (clocks[clock] == handle) {
            fprintf(stderr, "sleep %zu %" PRIu64 "\n", clock, due);
        }
    }
    return __real_hirsel_core_host_sleep_until(context, handle, due, site);
}


hirsel_outcome __real_hirsel_core_host_at(
    void *, uint8_t, uint64_t, uint64_t, uint64_t, uint64_t);

hirsel_outcome __wrap_hirsel_core_host_at(
    void *context, uint8_t op, uint64_t handle, uint64_t offset,
    uint64_t operand, uint64_t site) {
    if (trace_pack_reads && op == 37) fputs("read_at\n", stderr);
    return __real_hirsel_core_host_at(context, op, handle, offset, operand, site);
}
