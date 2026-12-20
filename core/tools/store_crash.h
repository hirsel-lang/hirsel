#pragma once
#include "hirsel_core_rt_host.h"

extern void *hirsel_core_store_crash_new(uint64_t);
extern void hirsel_core_store_crash_damage_seed(void *,uint64_t);
extern uint64_t hirsel_core_store_crash_manifest_inode(void *, uint8_t);
extern void hirsel_core_snapshot_phase(void *, uint64_t);
extern HirselCoreHostOutcome hirsel_core_store_crash_op(void *, uint8_t, uint8_t, uint64_t,
    const uint8_t *, size_t, uint8_t *, size_t, size_t);
extern uint64_t hirsel_core_store_crash_events(void *);
extern uint8_t hirsel_core_store_crash_acked(void *);
extern uint64_t hirsel_core_store_crash_floor(void *);
extern void hirsel_core_store_crash_sync_failure(void *, uint8_t);
extern uint64_t hirsel_core_store_crash_failed_syncs(void *);
extern void hirsel_core_store_crash_process_exit(void *);
extern void hirsel_core_store_crash_signal_exit(void *);
extern void hirsel_core_store_crash_free(void *);
extern uint8_t hirsel_core_store_crash_crashed(void *);
extern void hirsel_core_store_crash_expect_read_only(void *);
extern void hirsel_core_store_crash_journal_fork(void *);
extern uint8_t hirsel_core_store_crash_intercepted(const void *);
extern uint8_t hirsel_core_store_crash_load_snapshot(void *, const char *, size_t);

_Static_assert(sizeof(HirselCoreHostOutcome)==32, "provider outcome ABI");
