#include <stdint.h>
#include <stdio.h>
#include "hirsel_core_rt.h"

#if defined(__x86_64__)
#include <xmmintrin.h>
// MXCSR status flags are caller-clobbered.
static uint32_t read_state(void) { return _mm_getcsr() & ~63u; }
static void set_state(uint32_t word) { _mm_setcsr(word); }
static const uint32_t hostile = 0xffc0;
#elif defined(__aarch64__)
static uint32_t read_state(void) {
    uint64_t word;
    __asm__ volatile("mrs %0, fpcr" : "=r"(word));
    return (uint32_t)word;
}
static void set_state(uint32_t bits) {
    uint64_t word = bits;
    __asm__ volatile("msr fpcr, %0\n\tisb" : : "r"(word));
}
static const uint32_t hostile = 0x01c00000;
#else
#error "FP control probe requires x86-64 or AArch64"
#endif

typedef struct { uint8_t status_bits, failure; } ProbeResult;
extern ProbeResult PROBE_ENTRY(HirselCoreContext *, uint64_t, uint64_t);

static uint8_t enter(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg,
                     HirselCoreMainResult *out) {
    ProbeResult probe = PROBE_ENTRY(ctx, hirsel_core_entry_grant(cfg, 2, 0), 0);
    out->kind = probe.status_bits ? 2 : 0;
    out->exit = probe.status_bits;
    return probe.failure;
}

int main(void) {
    HirselCoreEntryRequirement clock = {.kind = 2};
    HirselCoreOsConfig cfg = {
        .root_limit = 1 << 20, .grant_mask = 1 << 2, .parameters = &clock, .parameters_len = 1
    };
    HirselCoreView name = {(const uint8_t *)"clock", 5};
    uint32_t saved = read_state();
    set_state(hostile);
    uint32_t before = read_state();
    uint8_t status = hirsel_core_os_run(&cfg, &name, enter);
    uint32_t after = read_state();
    set_state(saved);
    printf("guest exit %u, host control before %08x after %08x\n", status, before, after);
    return before == hostile && after == before ? status : 16;
}
