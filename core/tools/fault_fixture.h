/* The private startup and operation ABI for explicitly linked law fixtures. */
#ifndef HIRSEL_FAULT_FIXTURE_H
#define HIRSEL_FAULT_FIXTURE_H
#include "hirsel_core_rt_host.h"
#include "hirsel_core_rt_sites.h"
#include "hirsel_core_rt_tasks.h"

uint8_t hirsel_fault_law_fixture_start(const HirselCoreOsConfig *,
    const HirselCoreSourceTable *, HirselCoreEntry, bool units);

enum HirselFaultPoint {
    FAULT_TASK_SPAWNED,
    FAULT_HELPER_SPAWNED,
    FAULT_BEFORE_CHANNEL_SEND,
    FAULT_BEFORE_CHANNEL_RECEIVE,
    FAULT_BEFORE_JOIN,
    FAULT_AFTER_CONN_SEND,
    FAULT_BEFORE_HOST_OP,
    FAULT_BEFORE_HOST_AT,
    FAULT_BEFORE_HOST_STAT,
    FAULT_BEFORE_HOST_RENAME,
};
bool hirsel_fault_law_task_points(void (*)(uint8_t, HirselCoreContext *, HirselCoreTask *, uint8_t));
#endif
