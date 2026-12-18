#ifndef HIRSEL_PRIVATE_PROF_TARGET_H
#define HIRSEL_PRIVATE_PROF_TARGET_H
#include <stdint.h>

// Trusted attach issuer only. Initialize once from the original selection,
// then lend exclusively. Never copy or mutate a live lifetime.
typedef struct { uint64_t opaque[6]; } hirsel_prof_lifetime;
#define HIRSEL_PROF_SELECTED(pid, start_ticks, device, inode) \
    { { (pid), (start_ticks), (device), (inode), 0, 0 } }

// Negative errno on refusal. A failed open consumes a fresh selection.
// Ready returns 0 after validation, 1 on exit, or retires on observation
// failure. Close once after either successful readiness result or open.
int64_t hirsel_kernel_prof_open(hirsel_prof_lifetime *);
int64_t hirsel_kernel_prof_ready(hirsel_prof_lifetime *);
int64_t hirsel_kernel_prof_close(hirsel_prof_lifetime *);
#endif
