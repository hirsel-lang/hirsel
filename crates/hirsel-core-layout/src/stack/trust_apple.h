#ifndef HIRSEL_TRUST_APPLE_H
#define HIRSEL_TRUST_APPLE_H

#if defined(HIRSEL_TRUST_APPLE_HOST_TEST)
#elif defined(__APPLE__) && defined(__aarch64__) && (__is_target_os(macos) || __is_target_os(ios))
#else
#error unsupported Apple trust target
#endif

#include <stddef.h>
#include <stdint.h>

enum {
    HS_TRUST_OK = 0,
    HS_TRUST_UNKNOWN_ISSUER = 1,
    HS_TRUST_NAME_MISMATCH = 2,
    HS_TRUST_EXPIRED = 3,
    HS_TRUST_NOT_YET_VALID = 4,
    HS_TRUST_INVALID = 5,
    HS_TRUST_MAX_CHAIN = 16,
    HS_TRUST_MAX_ANCHORS = 64,
};

#pragma GCC visibility push(hidden)
// Evaluates a leaf-first DER chain with Apple SecTrust at `cf_absolute_time`
// (seconds since 2001-01-01T00:00:00Z). Network fetch is always disabled.
// When `anchors_only` is nonzero, trusts only the supplied DER anchors (an
// empty list trusts nothing). Supplying anchors with `anchors_only == 0` is
// refused with HS_TRUST_INVALID / errSecParam.
int32_t hs_trust_apple_evaluate(
    const uint8_t *const *chain_ptrs,
    const size_t *chain_lens,
    size_t chain_count,
    const uint8_t *const *anchor_ptrs,
    const size_t *anchor_lens,
    size_t anchor_count,
    uint8_t anchors_only,
    const uint8_t *name_ptr,
    size_t name_len,
    double cf_absolute_time,
    int64_t *out_status);
#pragma GCC visibility pop
#endif
