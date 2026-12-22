#ifdef __APPLE__
#define _DARWIN_C_SOURCE
#else
#define _DEFAULT_SOURCE
#endif
#include "native.h"

#include <errno.h>
#include <pthread.h>
#ifdef __APPLE__
#include <dispatch/dispatch.h>
#else
#include <semaphore.h>
#endif
#include <stdbool.h>
#include <stdlib.h>
#include <time.h>
#include <unistd.h>

HIRSEL_ABI_TEXT

static pthread_mutex_t pool_lock = PTHREAD_MUTEX_INITIALIZER;
static uint8_t cells[8];
static bool used[8];
static uint64_t made;
static uint64_t freed;
static uint64_t held;
static bool gated;
static pthread_once_t semaphore_once = PTHREAD_ONCE_INIT;
#ifdef __APPLE__
static dispatch_semaphore_t semaphore;

static void initialize_semaphore(void) {
    semaphore = dispatch_semaphore_create(0);
    if (semaphore == NULL) abort();
}

static void await_open(void) {
    pthread_once(&semaphore_once, initialize_semaphore);
    if (dispatch_semaphore_wait(semaphore, DISPATCH_TIME_FOREVER) != 0) abort();
}
#else
static sem_t semaphore;

static void initialize_semaphore(void) {
    if (sem_init(&semaphore, 0, 0) != 0) abort();
}

static void await_open(void) {
    pthread_once(&semaphore_once, initialize_semaphore);
    while (sem_wait(&semaphore) != 0) {
        if (errno != EINTR) abort();
    }
}
#endif

void *hfl_make(void) {
    uint8_t *cell = NULL;
    pthread_mutex_lock(&pool_lock);
    for (size_t i = 0; i < sizeof cells; ++i) {
        if (!used[i]) {
            used[i] = true;
            cells[i] = (uint8_t)++made;
            cell = &cells[i];
            break;
        }
    }
    pthread_mutex_unlock(&pool_lock);
    return cell;
}

void *hfl_make_w(void) { return hfl_make(); }

static void report_free(uint8_t number) {
    char line[11] = "freed ";
    size_t n = 6;
    if (number >= 100) line[n++] = '0' + number / 100;
    if (number >= 10) line[n++] = '0' + number / 10 % 10;
    line[n++] = '0' + number % 10;
    line[n++] = '\n';
    if (write(STDERR_FILENO, line, n) != (ssize_t)n) abort();
}

int32_t hfl_free(void *p) {
    pthread_mutex_lock(&pool_lock);
    size_t i = (uint8_t *)p - cells;
    if (i >= sizeof cells || !used[i]) abort();
    report_free(cells[i]);
    used[i] = false;
    ++freed;
    bool wait = gated;
    if (wait) ++held;
    pthread_mutex_unlock(&pool_lock);
    if (wait) await_open();
    return 0;
}

uint64_t hfl_freed(void) {
    pthread_mutex_lock(&pool_lock);
    uint64_t count = freed;
    pthread_mutex_unlock(&pool_lock);
    return count;
}

uint64_t hfl_made(void) {
    pthread_mutex_lock(&pool_lock);
    uint64_t count = made;
    pthread_mutex_unlock(&pool_lock);
    return count;
}

void *hfl_same(void *p) { return p; }

uint64_t hfl_mark(uint8_t *b_ptr, uint64_t b_len) {
    if (b_ptr == NULL) abort();
    for (uint64_t i = 0; i < b_len; ++i) b_ptr[i] = 0xab;
    return b_len;
}

uint64_t hfl_mark_w(uint8_t *b_ptr, uint64_t b_len) {
    return hfl_mark(b_ptr, b_len);
}

uint64_t hfl_loan_length(const uint8_t *b_ptr, uint64_t b_len) {
    if (b_ptr == NULL) abort();
    return b_len;
}

uint64_t hfl_loan_sum(const uint8_t *b_ptr, uint64_t b_len) {
    uint64_t sum = 0;
    for (uint64_t i = 0; i < b_len; ++i) sum += b_ptr[i];
    return sum;
}

uint64_t hfl_typed_loan_sum(const uint32_t *values, uint64_t len) {
    if (len > 3) return UINT64_MAX;
    uint64_t sum = 0;
    for (uint64_t i = 0; i < len; ++i) sum += values[i];
    return sum;
}

void hfl_typed_loan_squares(double *values, uint64_t len) {
    if (len > 4) return;
    for (uint64_t i = 0; i < len; ++i) values[i] = (double)(i * i);
}

uint64_t hfl_typed_loan_alignment(const uint64_t *values, uint64_t len) {
    (void)len;
    if (values == NULL) return UINT64_MAX;
    return (uintptr_t)values % _Alignof(uint64_t);
}

uint64_t hfl_typed_loan_nan(double *wide, uint64_t wide_len, float *narrow,
                            uint64_t narrow_len, uint8_t read) {
    if (wide_len != 1 || narrow_len != 1) return UINT64_MAX;
    uint64_t wide_bits;
    uint32_t narrow_bits;
    if (read == 1) {
        __builtin_memcpy(&wide_bits, wide, sizeof wide_bits);
        return wide_bits;
    }
    if (read == 2) {
        __builtin_memcpy(&narrow_bits, narrow, sizeof narrow_bits);
        return narrow_bits;
    }
    wide_bits = UINT64_C(0x7ff8dead00000001);
    narrow_bits = UINT32_C(0xff800001);
    __builtin_memcpy(wide, &wide_bits, sizeof wide_bits);
    __builtin_memcpy(narrow, &narrow_bits, sizeof narrow_bits);
    return 0;
}

int32_t hfl_gate(uint32_t on) {
    pthread_mutex_lock(&pool_lock);
    gated = on != 0;
    pthread_mutex_unlock(&pool_lock);
    return 0;
}

int32_t hfl_touch(void) {
    static const char line[] = "touched\n";
    if (write(STDERR_FILENO, line, sizeof line - 1) != sizeof line - 1) abort();
    return 0;
}

int32_t hfl_hold(void) {
    pthread_mutex_lock(&pool_lock);
    ++held;
    pthread_mutex_unlock(&pool_lock);
    await_open();
    return 0;
}

uint64_t hfl_held(void) {
    pthread_mutex_lock(&pool_lock);
    uint64_t count = held;
    pthread_mutex_unlock(&pool_lock);
    return count;
}

int32_t hfl_open(uint32_t n) {
    pthread_once(&semaphore_once, initialize_semaphore);
#ifdef __APPLE__
    for (uint32_t i = 0; i < n; ++i) dispatch_semaphore_signal(semaphore);
#else
    for (uint32_t i = 0; i < n; ++i) {
        if (sem_post(&semaphore) != 0) abort();
    }
#endif
    return 0;
}

// The address of a 16-byte aligned local is aligned only when the caller
// kept the stack aligned, because the compiler assumes it did.
static bool aligned_stack(void) {
    _Alignas(16) volatile uint8_t local[16];
    volatile uintptr_t at = (uintptr_t)local;
    return at % 16 == 0;
}

// Each argument is one decimal digit of the result, `a` the highest.
int64_t hfl_stacked_loan(uint64_t a, uint32_t b, uint16_t c, uint8_t d, uint64_t e,
                         const uint8_t *loan, uint64_t loan_len, int8_t g, int32_t h,
                         uint64_t i) {
    if (!aligned_stack() || loan_len != 6) return 0;
    int64_t n = (int64_t)a;
    n = n * 10 + (int64_t)b;
    n = n * 10 + (int64_t)c;
    n = n * 10 + (int64_t)d;
    n = n * 10 + (int64_t)e;
    n = n * 10 + loan[5];
    n = n * 10 - g;
    n = n * 10 - h;
    return n * 10 + (int64_t)i;
}

// The integers and then the floating-point arguments are octal digits, so
// the 17 of them fit a double exactly.
double hfl_stacked_floats(double a, uint64_t b, double c, uint64_t d, double e, uint64_t g,
                          double h, uint64_t i, double j, uint64_t k, double l, uint64_t m,
                          double n, uint64_t o, double p, float q, double r) {
    if (!aligned_stack()) return 0;
    const double digits[] = {(double)b, (double)d, (double)g, (double)i, (double)k, (double)m,
                             (double)o, a, c, e, h, j, l, n, p, q, r};
    double sum = 0;
    for (size_t at = 0; at < sizeof digits / sizeof digits[0]; ++at) sum = sum * 8 + digits[at];
    return sum;
}

static int (*volatile magnitude)(int) = abs;

int32_t hfl_system_pointer(int32_t x) { return magnitude(x); }

uint64_t hfl_boot_time(void) {
#ifdef __APPLE__
    const clockid_t clock = CLOCK_MONOTONIC_RAW;
#else
    const clockid_t clock = CLOCK_BOOTTIME;
#endif
    struct timespec now;
    if (clock_gettime(clock, &now) != 0) abort();
    return (uint64_t)now.tv_sec * 1000000000 + (uint64_t)now.tv_nsec;
}
