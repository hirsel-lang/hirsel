#define _POSIX_C_SOURCE 200809L
#include "native.h"
#include <stdatomic.h>
#include <time.h>
#include <unistd.h>

HIRSEL_ABI_TEXT

extern long hs_sample_tick_rate(void);

enum { ORDER = 60, CYCLES, INSTRUCTIONS, STAT };
enum { CHILD = 1, CYCLE, INSTRUCTION, SELF };
struct ticket {
    uint32_t version, operation, pid, parent;
};

static atomic_flag busy = ATOMIC_FLAG_INIT;
static unsigned position;

static int number(const char **cursor, const char *end, uint64_t *value) {
    const char *p = *cursor;
    uint64_t n = 0;
    while (p < end && *p >= '0' && *p <= '9') {
        unsigned digit = *p++ - '0';
        if (n > (UINT64_MAX - digit) / 10) return 0;
        n = n * 10 + digit;
    }
    if (p == *cursor || p == end || *p != ' ') return 0;
    *cursor = p + 1;
    *value = n;
    return 1;
}

static int sample_stat(const struct ticket *t, uint64_t *total) {
    char text[4096];
    ssize_t n = read(STAT + position, text, sizeof text);
    if (n <= 0 || n == sizeof text || text[n - 1] != '\n') return 0;
    const char *p = text, *end = text + n;
    uint64_t pid, parent, user, system;
    if (!number(&p, end, &pid) || !pid || p == end || *p != '(') return 0;
    const char *after = end;
    while (after > p && after[-1] != ')') --after;
    if (after == p || end - after < 4 || after[0] != ' ' || after[2] != ' ' ||
        after[1] == 'Z' || after[1] == 'X') return 0;
    p = after + 3;
    if (!number(&p, end, &parent) || parent != t->parent) return 0;
    if (t->operation != SELF) return pid == t->pid;
    for (unsigned field = 5; field < 14; ++field) {
        const char *start = p;
        while (p < end && *p != ' ') ++p;
        if (p == start || p == end) return 0;
        ++p;
    }
    if (!number(&p, end, &user) || !number(&p, end, &system) || user > UINT64_MAX - system)
        return 0;
    *total = user + system;
    return 1;
}

static uint8_t sample(unsigned op, uint64_t *out, uint64_t len) {
    struct ticket t;
    uint64_t value = 0, hz = 0;
    if (atomic_flag_test_and_set(&busy)) return 0;
    // A failed endpoint invalidates the trial, including all subsequent reads.
    if (len != (op == SELF ? 2 : 1) || position >= 8 ||
        read(ORDER, &t, sizeof t) != sizeof t || t.version != 0x48530100 ||
        t.operation != op || !t.parent || !sample_stat(&t, &value)) return 0;
    if (op == SELF) {
        long rate = hs_sample_tick_rate();
        if (rate <= 0) return 0;
        hz = rate;
    } else if (op == CHILD) {
        struct timespec time;
        if (!t.pid || t.pid > 0x1fffffff ||
            clock_gettime((clockid_t)((~t.pid << 3) | 2), &time)) return 0;
        value = (uint64_t)time.tv_sec * 1000000000 + time.tv_nsec;
    } else if (read(op == CYCLE ? CYCLES : INSTRUCTIONS, &value, sizeof value) != sizeof value) {
        return 0;
    }
    ++position;
    out[0] = value;
    if (op == SELF) out[1] = hz;
    atomic_flag_clear(&busy);
    return 1;
}

uint8_t hsm_child_cpu(uint64_t *out, uint64_t len) { return sample(CHILD, out, len); }
uint8_t hsm_cycles(uint64_t *out, uint64_t len) { return sample(CYCLE, out, len); }
uint8_t hsm_instructions(uint64_t *out, uint64_t len) { return sample(INSTRUCTION, out, len); }
uint8_t hsm_self_ticks(uint64_t *out, uint64_t len) { return sample(SELF, out, len); }

uint64_t hsm_mono_ns(void) {
    struct timespec time;
    if (clock_gettime(CLOCK_MONOTONIC, &time)) return 0;
    return (uint64_t)time.tv_sec * 1000000000ULL + (uint64_t)time.tv_nsec;
}
