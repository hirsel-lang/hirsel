// Linked only into allocation measurement executables.
#include <fcntl.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdlib.h>
#include <sys/mman.h>
#include <unistd.h>

static _Atomic uint64_t *calls;

__attribute__((constructor)) static void start_counter(void) {
    const char *path = getenv("HIRSEL_BENCH_C_ALLOC");
    if (!path) return;
    int fd = open(path, O_RDWR | O_CREAT | O_EXCL | O_CLOEXEC, 0600);
    if (fd < 0 || ftruncate(fd, sizeof(*calls)) < 0) _exit(81);
    void *mapping = mmap(NULL, sizeof(*calls), PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    close(fd);
    if (mapping == MAP_FAILED) _exit(82);
    calls = mapping;
}

void *__real_malloc(size_t);
void *__real_calloc(size_t, size_t);
void *__real_realloc(void *, size_t);
void *__real_aligned_alloc(size_t, size_t);
int __real_posix_memalign(void **, size_t, size_t);

static void count_success(void) {
    if (calls) atomic_fetch_add_explicit(calls, 1, memory_order_relaxed);
}

void *__wrap_malloc(size_t size) {
    void *ptr = __real_malloc(size);
    if (ptr) count_success();
    return ptr;
}

void *__wrap_calloc(size_t count, size_t size) {
    void *ptr = __real_calloc(count, size);
    if (ptr) count_success();
    return ptr;
}

void *__wrap_realloc(void *ptr, size_t size) {
    ptr = __real_realloc(ptr, size);
    if (ptr) count_success();
    return ptr;
}

void *__wrap_aligned_alloc(size_t alignment, size_t size) {
    void *ptr = __real_aligned_alloc(alignment, size);
    if (ptr) count_success();
    return ptr;
}

int __wrap_posix_memalign(void **ptr, size_t alignment, size_t size) {
    int result = __real_posix_memalign(ptr, alignment, size);
    if (result == 0) count_success();
    return result;
}
