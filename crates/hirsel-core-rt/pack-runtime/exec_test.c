#include "pack_runtime.h"
#include <assert.h>
#include <stdio.h>
extern int32_t hpr_fixture(uint32_t);

int main(void) {
    int error;
    assert(!hpr_open(1, 0, 1, 2, 3, 10, &error, 1) && error == ENOTSUP);
    assert(!hpr_fixture(0) && hpr_fixture(0) == -1);
    uint64_t room;
    assert(!hpr_widen_unit_root(1, 101, &room, 1));
    assert(hpr_widen_unit_root(21, 100, &room, 1) == 2 && room == 20);
    assert(hpr_widen_unit_root(20, 100, &room, 1) == 1);
    assert(hpr_give_back_unit_root(41, &room, 1) == 2 && room == 40);
    assert(hpr_give_back_unit_root(20, &room, 1) == 1);
    for (unsigned i = 0; i < 3; i++) {
        assert(!hpr_open(1, 0, 1 + (i == 0), 2 + (i == 1), 3 + (i == 2), 10, &error, 1));
        assert(error == EPERM && !hpr_fixture(3));
    }
    for (unsigned i = 91; i <= 93; i += 2) {
        assert(!hpr_open(i, 0, 1, 2, 3, 10, &error, 1));
        assert(error == EACCES && !hpr_fixture(3));
    }
    void *s = hpr_open(92, 1, 1, 2, 3, 0, &error, 1);
    assert(s && hpr_admit_entry(s) == EACCES && hpr_admit_entry(s) == EINVAL);
    hpr_retire(s);
    s = hpr_open(1, 1, 1, 2, 3, 0, &error, 1);
    uint64_t info[4];
    assert(s && !hpr_admit_entry(s) && !hpr_collect(s, info, 4) && info[2] && info[3] == 17);
    hpr_retire(s);
    assert(!hpr_fixture(3));
    s = hpr_open(1, 0, 1, 2, 3, 10, &error, 1);
    assert(s && hpr_admit_entry(s) == EINVAL && hpr_registration(s) == 101);
    assert(!hpr_publish(s, 0, 101, 0) && !hpr_admit_entry(s));
    assert(hpr_stage(s, 90, 1, 0) == EPERM);
    assert(!hpr_stage(s, 2, 1, 7));
    assert(hpr_publish(s, 0, 102, 7) == EPERM);
    assert(hpr_publish(s, 1, 102, 8) == EPERM);
    assert(hpr_publish(s, 1, 101, 7) == EPERM);
    assert(!hpr_fixture(1) && hpr_publish(s, 1, 102, 7) == EPERM);
    assert(hpr_fixture(4) == 1 && hpr_abandon(s, 101) == EPERM && !hpr_abandon(s, 102));
    assert(!hpr_stage(s, 3, 1, 0) && !hpr_publish(s, 1, 103, 0));
    assert(!hpr_collect(s, info, 4) && info[0] == 2 && info[1] == 10 && !info[2]);
    assert(hpr_stage(s, 4, 2, 0) == ENOSPC);
    assert(!hpr_fixture(2) && !hpr_collect(s, info, 4) && !info[1]);
    assert(!hpr_fixture(7) && !hpr_stage(s, 4, 2, 7) && !hpr_publish(s, 2, 104, 7));
    assert(!hpr_request_stop(s, 0) && !hpr_collect(s, info, 4) && !info[2]);
    assert(hpr_stage(s, 5, 3, 0) == EINVAL);
    assert(!hpr_request_stop(s, 1) && !hpr_collect(s, info, 4) && info[2] && info[3] == 256);
    hpr_retire(s);
    assert(!hpr_fixture(3) && hpr_fixture(4) == 3 && hpr_fixture(5) == 1 && hpr_fixture(6) == 3);
    puts("execution scope, grants, admission, registration, lease, retirement and root operations passed");
}
