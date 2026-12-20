#include "pack_runtime.h"
#include "place.h"
#include "platform.h"

extern const unsigned long hpr_imports[];
static uint64_t registry[4];
void *hirsel_pool_registry(void) { return registry; }
const unsigned long *hirsel_pool_addresses(void) { return hpr_imports; }

void *hpr_pages(size_t n) {
    void *p = mmap(NULL, n, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON, -1, 0);
    return p == MAP_FAILED ? NULL : p;
}

long hirsel_core_slot_map(Record *slot, const uint8_t *src, size_t n, size_t entry) {
    if (!src || entry >= n || slot->text) return -EINVAL;
    void *text = hpr_pages(n);
    if (!text) return -errno;
    memcpy(text, src, n);
    sys_icache_invalidate(text, n);
    if (mprotect(text, n, PROT_READ | PROT_EXEC)) {
        int error = errno;
        munmap(text, n);
        return -error;
    }
    *slot = (Record){(uintptr_t)text, n, UINT64_MAX, (uintptr_t)text + entry, 0};
    return 0;
}

long hpr_close_mapping(uint64_t fd) {
    return fd == UINT64_MAX || !close(fd) ? 0 : -errno;
}
