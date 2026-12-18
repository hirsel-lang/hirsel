#define HIRSEL_TRUST_APPLE_HOST_TEST 1
#include "trust_apple.h"
#include <assert.h>
#include <math.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

typedef const void *cf_ref_t;
typedef int32_t os_status_t;
typedef intptr_t cf_index_t;

typedef struct {
    cf_index_t version;
    cf_ref_t (*retain)(cf_ref_t, cf_ref_t);
    void (*release)(cf_ref_t, cf_ref_t);
    cf_ref_t (*copy_description)(cf_ref_t);
    uint8_t (*equal)(cf_ref_t, cf_ref_t);
} cf_array_callbacks_t;

const cf_array_callbacks_t kCFTypeArrayCallBacks = {0};

enum { MAX_SLOTS = 256 };

typedef struct {
    bool live;
    double date_val;
    intptr_t err_code;
} slot_t;

static struct {
    slot_t slots[MAX_SLOTS];
    int live_refs;
    int call_index;
    int fail_at;
    double before;
    double after;
    bool eval_accept;
    intptr_t eval_err;
    bool eval_null_err;
    int eval_called;
    int fetch_called;
    uint8_t fetch_val;
    int anchors_set_called;
    cf_index_t anchors_set_count;
    int anchors_only_called;
    uint8_t anchors_only_val;
} fake;

static void reset_fake(void) {
    memset(&fake, 0, sizeof(fake));
    fake.before = 100.0;
    fake.after = 200.0;
    fake.eval_accept = true;
}

static bool should_fail(void) {
    fake.call_index++;
    return fake.fail_at > 0 && fake.call_index == fake.fail_at;
}

static cf_ref_t alloc_ref(double date_val, intptr_t err_code) {
    for (int i = 1; i < MAX_SLOTS; i++) {
        if (!fake.slots[i].live) {
            fake.slots[i].live = true;
            fake.slots[i].date_val = date_val;
            fake.slots[i].err_code = err_code;
            fake.live_refs++;
            return &fake.slots[i];
        }
    }
    assert(0 && "out of fake CF slots");
    return NULL;
}

void CFRelease(cf_ref_t value) {
    assert(value != NULL);
    const slot_t *s = value;
    int idx = (int)(s - fake.slots);
    assert(idx > 0 && idx < MAX_SLOTS);
    assert(fake.slots[idx].live);
    fake.slots[idx].live = false;
    fake.live_refs--;
    assert(fake.live_refs >= 0);
}

cf_ref_t CFDataCreate(cf_ref_t allocator, const uint8_t *bytes, cf_index_t length) {
    assert(allocator == NULL);
    (void)bytes;
    assert(length >= 0);
    if (should_fail()) return NULL;
    return alloc_ref(0.0, 0);
}

cf_ref_t CFArrayCreate(cf_ref_t allocator, const cf_ref_t *values, cf_index_t count,
                       const cf_array_callbacks_t *callbacks) {
    assert(allocator == NULL);
    assert(callbacks == &kCFTypeArrayCallBacks);
    assert(count >= 0);
    for (cf_index_t i = 0; i < count; i++) {
        assert(values != NULL && values[i] != NULL);
    }
    if (should_fail()) return NULL;
    return alloc_ref(0.0, (intptr_t)count);
}

cf_ref_t CFStringCreateWithBytes(cf_ref_t allocator, const uint8_t *bytes, cf_index_t count,
                                 uint32_t encoding, uint8_t external) {
    assert(allocator == NULL && bytes != NULL && count > 0);
    assert(encoding == 0x08000100u && external == 0);
    if (should_fail()) return NULL;
    return alloc_ref(0.0, 0);
}

cf_ref_t CFDateCreate(cf_ref_t allocator, double seconds) {
    assert(allocator == NULL);
    if (should_fail()) return NULL;
    return alloc_ref(seconds, 0);
}

double CFDateGetAbsoluteTime(cf_ref_t date) {
    const slot_t *s = date;
    assert(s != NULL && s->live);
    return s->date_val;
}

cf_index_t CFErrorGetCode(cf_ref_t error) {
    const slot_t *s = error;
    assert(s != NULL && s->live);
    return s->err_code;
}

cf_ref_t SecCertificateCreateWithData(cf_ref_t allocator, cf_ref_t data) {
    assert(allocator == NULL && data != NULL);
    if (should_fail()) return NULL;
    return alloc_ref(0.0, 0);
}

cf_ref_t SecCertificateCopyNotValidBeforeDate(cf_ref_t cert) {
    assert(cert != NULL);
    if (should_fail()) return NULL;
    return alloc_ref(fake.before, 0);
}

cf_ref_t SecCertificateCopyNotValidAfterDate(cf_ref_t cert) {
    assert(cert != NULL);
    if (should_fail()) return NULL;
    return alloc_ref(fake.after, 0);
}

cf_ref_t SecPolicyCreateSSL(uint8_t server, cf_ref_t name) {
    assert(server == 1 && name != NULL);
    if (should_fail()) return NULL;
    return alloc_ref(0.0, 0);
}

os_status_t SecTrustCreateWithCertificates(cf_ref_t certificates, cf_ref_t policies, cf_ref_t *trust) {
    assert(certificates != NULL && policies != NULL && trust != NULL);
    if (should_fail()) return -2070;
    *trust = alloc_ref(0.0, 0);
    return 0;
}

os_status_t SecTrustSetVerifyDate(cf_ref_t trust, cf_ref_t date) {
    assert(trust != NULL && date != NULL);
    if (should_fail()) return -50;
    return 0;
}

os_status_t SecTrustSetNetworkFetchAllowed(cf_ref_t trust, uint8_t allowed) {
    assert(trust != NULL);
    fake.fetch_called++;
    fake.fetch_val = allowed;
    if (should_fail()) return -50;
    return 0;
}

os_status_t SecTrustSetAnchorCertificates(cf_ref_t trust, cf_ref_t anchors) {
    assert(trust != NULL && anchors != NULL);
    const slot_t *s = anchors;
    fake.anchors_set_called++;
    fake.anchors_set_count = s->err_code;
    if (should_fail()) return -50;
    return 0;
}

os_status_t SecTrustSetAnchorCertificatesOnly(cf_ref_t trust, uint8_t only) {
    assert(trust != NULL);
    fake.anchors_only_called++;
    fake.anchors_only_val = only;
    if (should_fail()) return -50;
    return 0;
}

bool SecTrustEvaluateWithError(cf_ref_t trust, cf_ref_t *error) {
    assert(trust != NULL && error != NULL);
    assert(fake.fetch_called == 1 && fake.fetch_val == 0);
    fake.eval_called++;
    if (fake.eval_accept) {
        *error = NULL;
        return true;
    }
    *error = fake.eval_null_err ? NULL : alloc_ref(0.0, fake.eval_err);
    return false;
}

int main(void) {
    const uint8_t leaf[] = {0x30, 0x03, 0x01, 0x01, 0x00};
    const uint8_t inter[] = {0x30, 0x03, 0x01, 0x01, 0x01};
    const uint8_t root[] = {0x30, 0x03, 0x01, 0x01, 0x02};
    const uint8_t *chain[] = {leaf, inter};
    const size_t chain_lens[] = {sizeof(leaf), sizeof(inter)};
    const uint8_t *anchors[] = {root};
    const size_t anchor_lens[] = {sizeof(root)};
    const uint8_t name[] = "alpha.test";
    int64_t status = 999;

    // 1. Valid system evaluation.
    reset_fake();
    assert(hs_trust_apple_evaluate(chain, chain_lens, 2, NULL, NULL, 0, 0,
                                   name, sizeof(name) - 1, 150.0, &status) == HS_TRUST_OK);
    assert(status == 0 && fake.live_refs == 0 && fake.eval_called == 1);
    assert(fake.fetch_called == 1 && fake.fetch_val == 0);
    assert(fake.anchors_set_called == 0 && fake.anchors_only_called == 0);

    // 2. Valid anchors-only evaluation.
    reset_fake();
    assert(hs_trust_apple_evaluate(chain, chain_lens, 2, anchors, anchor_lens, 1, 1,
                                   name, sizeof(name) - 1, 150.0, &status) == HS_TRUST_OK);
    assert(status == 0 && fake.live_refs == 0 && fake.eval_called == 1);
    assert(fake.anchors_set_called == 1 && fake.anchors_set_count == 1);
    assert(fake.anchors_only_called == 1 && fake.anchors_only_val == 1);

    // 3. Empty anchors-only passes 0 anchors with only=1 (no system fallback).
    reset_fake();
    fake.eval_accept = false;
    fake.eval_err = -67843;
    assert(hs_trust_apple_evaluate(chain, chain_lens, 1, NULL, NULL, 0, 1,
                                   name, sizeof(name) - 1, 150.0, &status) == HS_TRUST_UNKNOWN_ISSUER);
    assert(status == -67843 && fake.live_refs == 0);
    assert(fake.anchors_set_called == 1 && fake.anchors_set_count == 0);
    assert(fake.anchors_only_called == 1 && fake.anchors_only_val == 1);

    // 4. Mixing anchors with anchors_only=0 refused.
    reset_fake();
    assert(hs_trust_apple_evaluate(chain, chain_lens, 1, anchors, anchor_lens, 1, 0,
                                   name, sizeof(name) - 1, 150.0, &status) == HS_TRUST_INVALID);
    assert(status == -50 && fake.live_refs == 0 && fake.eval_called == 0);

    // 5. Bounds and invalid inputs.
    reset_fake();
    assert(hs_trust_apple_evaluate(NULL, NULL, 0, NULL, NULL, 0, 0,
                                   name, sizeof(name) - 1, 150.0, &status) == HS_TRUST_INVALID);
    assert(status == -26275 && fake.live_refs == 0);
    assert(hs_trust_apple_evaluate(chain, chain_lens, HS_TRUST_MAX_CHAIN + 1, NULL, NULL, 0, 0,
                                   name, sizeof(name) - 1, 150.0, &status) == HS_TRUST_INVALID);
    assert(status == -50 && fake.live_refs == 0);
    assert(hs_trust_apple_evaluate(chain, chain_lens, 1, anchors, anchor_lens, HS_TRUST_MAX_ANCHORS + 1, 1,
                                   name, sizeof(name) - 1, 150.0, &status) == HS_TRUST_INVALID);
    assert(status == -50 && fake.live_refs == 0);
    assert(hs_trust_apple_evaluate(chain, chain_lens, 1, NULL, NULL, 0, 0,
                                   name, sizeof(name) - 1, NAN, &status) == HS_TRUST_INVALID);
    assert(status == -50 && fake.live_refs == 0);

    // 6. Leaf validity checks before SecTrustEvaluateWithError.
    reset_fake();
    assert(hs_trust_apple_evaluate(chain, chain_lens, 1, NULL, NULL, 0, 0,
                                   name, sizeof(name) - 1, 200.1, &status) == HS_TRUST_EXPIRED);
    assert(status == -67818 && fake.eval_called == 0 && fake.live_refs == 0);

    reset_fake();
    assert(hs_trust_apple_evaluate(chain, chain_lens, 1, NULL, NULL, 0, 0,
                                   name, sizeof(name) - 1, 99.9, &status) == HS_TRUST_NOT_YET_VALID);
    assert(status == -67819 && fake.eval_called == 0 && fake.live_refs == 0);

    reset_fake();
    fake.before = 300.0;
    assert(hs_trust_apple_evaluate(chain, chain_lens, 1, NULL, NULL, 0, 0,
                                   name, sizeof(name) - 1, 150.0, &status) == HS_TRUST_INVALID);
    assert(status == -26275 && fake.eval_called == 0 && fake.live_refs == 0);

    // 7. Error code mappings.
    const struct { intptr_t code; int32_t want; } cases[] = {
        {-25318, HS_TRUST_UNKNOWN_ISSUER},
        {-67843, HS_TRUST_UNKNOWN_ISSUER},
        {-67602, HS_TRUST_NAME_MISMATCH},
        {-67818, HS_TRUST_EXPIRED},
        {-67819, HS_TRUST_NOT_YET_VALID},
        {-67901, HS_TRUST_INVALID},
    };
    for (size_t i = 0; i < sizeof(cases) / sizeof(cases[0]); i++) {
        reset_fake();
        fake.eval_accept = false;
        fake.eval_err = cases[i].code;
        assert(hs_trust_apple_evaluate(chain, chain_lens, 1, NULL, NULL, 0, 0,
                                       name, sizeof(name) - 1, 150.0, &status) == cases[i].want);
        assert(status == (int64_t)cases[i].code && fake.live_refs == 0);
    }

    reset_fake();
    fake.eval_accept = false;
    fake.eval_null_err = true;
    assert(hs_trust_apple_evaluate(chain, chain_lens, 1, NULL, NULL, 0, 0,
                                   name, sizeof(name) - 1, 150.0, &status) == HS_TRUST_INVALID);
    assert(status == -2070 && fake.live_refs == 0);

    // 8. Exhaustive failure injection: every failing CF/Security call returns INVALID with 0 leaks.
    reset_fake();
    assert(hs_trust_apple_evaluate(chain, chain_lens, 2, anchors, anchor_lens, 1, 1,
                                   name, sizeof(name) - 1, 150.0, &status) == HS_TRUST_OK);
    int total_calls = fake.call_index;
    assert(total_calls >= 15);
    for (int k = 1; k <= total_calls; k++) {
        reset_fake();
        fake.fail_at = k;
        assert(hs_trust_apple_evaluate(chain, chain_lens, 2, anchors, anchor_lens, 1, 1,
                                       name, sizeof(name) - 1, 150.0, &status) == HS_TRUST_INVALID);
        assert(status != 0 && fake.eval_called == 0 && fake.live_refs == 0);
    }
    return 0;
}
