#include "hirsel_core_rt_host.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "store_crash.h"

static void *state;
static uint8_t buf[16];

static uint64_t issue(uint8_t op, uint8_t mode, uint64_t id, const char *path, size_t len) {
    HirselCoreHostOutcome r = hirsel_core_store_crash_op(state, op, mode, id,
        (const uint8_t *)path, strlen(path), buf, len, sizeof buf);
    assert(!r.error.tag && !r.status && r.written == len);
    return r.value;
}

int main(void) {
    state = hirsel_core_store_crash_new(1);
    uint64_t id = issue(0, 3, 0, "data", 0);
    memcpy(buf, "old", 3);
    issue(2, 0, id, "", 3);
    issue(16, 0, id, "", 0);
    issue(17, 0, 0, "", 0);
    issue(3, 0, id, "", 0);
    hirsel_core_snapshot_phase(state, 1);
    id = issue(0, 4, 0, "data", 0);
    memcpy(buf, "new", 3);
    issue(2, 0, id, "", 3);
    HirselCoreHostOutcome cut = hirsel_core_store_crash_op(state, 16, 0, id, NULL, 0, NULL, 0, 0);
    assert(cut.error.tag == 5 && cut.error.code == 125 && hirsel_core_store_crash_intercepted(state));
    hirsel_core_store_crash_process_exit(state);
    hirsel_core_snapshot_phase(state, 2);
    id = issue(0, 0, 0, "data", 0);
    assert(issue(1, 0, id, "", 0) == 3 && !memcmp(buf, "old", 3));
    issue(3, 0, id, "", 0);
    hirsel_core_store_crash_free(state);
    assert(!unsetenv("HIRSEL_W2_DUMP_DIR"));
    state = hirsel_core_store_crash_new(UINT64_MAX);
    assert(!hirsel_core_store_crash_load_snapshot(state, "bad", 3));
    assert(hirsel_core_store_crash_load_snapshot(state, "good", 4));
    hirsel_core_snapshot_phase(state, 2);
    assert(hirsel_core_store_crash_acked(state) && hirsel_core_store_crash_floor(state) == 17 && hirsel_core_store_crash_events(state) == 91);
    id = issue(0, 0, 0, "nested/file", 0);
    assert(issue(1, 0, id, "", 0) == 5 && !memcmp(buf, "saved", 5));
    issue(3, 0, id, "", 0);
    hirsel_core_store_crash_free(state);
    puts("Store ABI: cut before sync restored old bytes, refused symlink, recovered nested snapshot");
}
