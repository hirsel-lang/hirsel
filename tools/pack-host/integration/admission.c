#include "native.h"
#include <errno.h>
#include <string.h>

typedef struct { const char *data; uint64_t length; } PoolName;
extern uint64_t hirsel_pack_open_pool(PoolName);
extern int64_t hirsel_core_pool_admit(uint64_t, const void *, uint64_t, const void *, void *);
extern int64_t hirsel_core_pool_evict(uint64_t, const void *);

int32_t hpr_fixture(const uint8_t *raw, uint64_t n, const uint8_t *pin, uint64_t length,
                    const uint8_t *key, uint64_t size) {
    if (size != 32 || length != 32) return EINVAL;
    uint64_t pool = hirsel_pack_open_pool((PoolName){"pool", 4});
    if (!n) return -hirsel_core_pool_evict(pool, key);
    uint8_t actual[32];
    int rc = -hirsel_core_pool_admit(pool, raw, n, pin, actual);
    if (rc) return rc;
    return memcmp(actual, key, sizeof(actual)) ? EINVAL : 0;
}
