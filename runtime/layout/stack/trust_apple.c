#include "trust_apple.h"
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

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

#pragma GCC visibility push(default)
extern const cf_array_callbacks_t kCFTypeArrayCallBacks;
extern void CFRelease(cf_ref_t value);
extern cf_ref_t CFDataCreate(cf_ref_t allocator, const uint8_t *bytes, cf_index_t length);
extern cf_ref_t CFArrayCreate(
    cf_ref_t allocator,
    const cf_ref_t *values,
    cf_index_t count,
    const cf_array_callbacks_t *callbacks);
extern cf_ref_t CFStringCreateWithBytes(
    cf_ref_t allocator,
    const uint8_t *bytes,
    cf_index_t count,
    uint32_t encoding,
    uint8_t external);
extern cf_ref_t CFDateCreate(cf_ref_t allocator, double seconds);
extern double CFDateGetAbsoluteTime(cf_ref_t date);
extern cf_index_t CFErrorGetCode(cf_ref_t error);

extern cf_ref_t SecCertificateCreateWithData(cf_ref_t allocator, cf_ref_t data);
extern cf_ref_t SecCertificateCopyNotValidBeforeDate(cf_ref_t cert);
extern cf_ref_t SecCertificateCopyNotValidAfterDate(cf_ref_t cert);
extern cf_ref_t SecPolicyCreateSSL(uint8_t server, cf_ref_t name);
extern os_status_t SecTrustCreateWithCertificates(
    cf_ref_t certificates,
    cf_ref_t policies,
    cf_ref_t *trust);
extern os_status_t SecTrustSetVerifyDate(cf_ref_t trust, cf_ref_t date);
extern os_status_t SecTrustSetNetworkFetchAllowed(cf_ref_t trust, uint8_t allowed);
extern os_status_t SecTrustSetAnchorCertificates(cf_ref_t trust, cf_ref_t anchors);
extern os_status_t SecTrustSetAnchorCertificatesOnly(cf_ref_t trust, uint8_t only);
extern bool SecTrustEvaluateWithError(cf_ref_t trust, cf_ref_t *error);
#pragma GCC visibility pop

enum {
    CF_STRING_ENCODING_UTF8 = 0x08000100u,
    ERR_SEC_PARAM = -50,
    ERR_SEC_ALLOCATE = -108,
    ERR_SEC_INTERNAL_COMPONENT = -2070,
    ERR_SEC_CREATE_CHAIN_FAILED = -25318,
    ERR_SEC_DECODE = -26275,
    ERR_SEC_HOST_NAME_MISMATCH = -67602,
    ERR_SEC_CERTIFICATE_EXPIRED = -67818,
    ERR_SEC_CERTIFICATE_NOT_VALID_YET = -67819,
    ERR_SEC_NOT_TRUSTED = -67843,
};

static bool is_finite_f64(double x) {
    return (x == x) && ((x - x) == 0.0);
}

static void release_if(cf_ref_t ref) {
    if (ref != NULL) {
        CFRelease(ref);
    }
}

static cf_ref_t decode_cert(const uint8_t *der, size_t len, int64_t *status) {
    if ((len > 0 && der == NULL) || len > (size_t)PTRDIFF_MAX) {
        *status = ERR_SEC_PARAM;
        return NULL;
    }
    cf_ref_t data = CFDataCreate(NULL, der, (cf_index_t)len);
    if (data == NULL) {
        *status = ERR_SEC_ALLOCATE;
        return NULL;
    }
    cf_ref_t cert = SecCertificateCreateWithData(NULL, data);
    CFRelease(data);
    if (cert == NULL) {
        *status = ERR_SEC_DECODE;
        return NULL;
    }
    return cert;
}

static int32_t map_error(int64_t code) {
    switch (code) {
    case ERR_SEC_CREATE_CHAIN_FAILED:
    case ERR_SEC_NOT_TRUSTED:
        return HS_TRUST_UNKNOWN_ISSUER;
    case ERR_SEC_HOST_NAME_MISMATCH:
        return HS_TRUST_NAME_MISMATCH;
    case ERR_SEC_CERTIFICATE_EXPIRED:
        return HS_TRUST_EXPIRED;
    case ERR_SEC_CERTIFICATE_NOT_VALID_YET:
        return HS_TRUST_NOT_YET_VALID;
    default:
        return HS_TRUST_INVALID;
    }
}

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
    int64_t *out_status) {
    int32_t result = HS_TRUST_INVALID;
    int64_t status = ERR_SEC_INTERNAL_COMPONENT;
    cf_ref_t chain_refs[HS_TRUST_MAX_CHAIN];
    cf_ref_t anchor_refs[HS_TRUST_MAX_ANCHORS];
    size_t chain_decoded = 0;
    size_t anchor_decoded = 0;
    cf_ref_t chain_arr = NULL;
    cf_ref_t anchor_arr = NULL;
    cf_ref_t name_ref = NULL;
    cf_ref_t policy_ref = NULL;
    cf_ref_t trust = NULL;
    cf_ref_t date_ref = NULL;
    cf_ref_t error = NULL;

    if (chain_count == 0) {
        status = ERR_SEC_DECODE;
        goto cleanup;
    }
    if (chain_count > HS_TRUST_MAX_CHAIN || anchor_count > HS_TRUST_MAX_ANCHORS ||
        chain_ptrs == NULL || chain_lens == NULL ||
        (anchor_count > 0 && (anchor_ptrs == NULL || anchor_lens == NULL)) ||
        (anchors_only == 0 && anchor_count > 0) ||
        name_len == 0 || name_ptr == NULL || name_len > (size_t)PTRDIFF_MAX ||
        !is_finite_f64(cf_absolute_time)) {
        status = ERR_SEC_PARAM;
        goto cleanup;
    }

    cf_ref_t leaf = decode_cert(chain_ptrs[0], chain_lens[0], &status);
    if (leaf == NULL) {
        goto cleanup;
    }
    chain_refs[chain_decoded++] = leaf;

    cf_ref_t before_ref = SecCertificateCopyNotValidBeforeDate(leaf);
    if (before_ref == NULL) {
        status = ERR_SEC_DECODE;
        goto cleanup;
    }
    double before = CFDateGetAbsoluteTime(before_ref);
    CFRelease(before_ref);

    cf_ref_t after_ref = SecCertificateCopyNotValidAfterDate(leaf);
    if (after_ref == NULL) {
        status = ERR_SEC_DECODE;
        goto cleanup;
    }
    double after = CFDateGetAbsoluteTime(after_ref);
    CFRelease(after_ref);

    if (!is_finite_f64(before) || !is_finite_f64(after) || before > after) {
        status = ERR_SEC_DECODE;
        goto cleanup;
    }
    if (cf_absolute_time > after) {
        result = HS_TRUST_EXPIRED;
        status = ERR_SEC_CERTIFICATE_EXPIRED;
        goto cleanup;
    }
    if (cf_absolute_time < before) {
        result = HS_TRUST_NOT_YET_VALID;
        status = ERR_SEC_CERTIFICATE_NOT_VALID_YET;
        goto cleanup;
    }

    for (size_t i = 1; i < chain_count; i++) {
        cf_ref_t cert = decode_cert(chain_ptrs[i], chain_lens[i], &status);
        if (cert == NULL) {
            goto cleanup;
        }
        chain_refs[chain_decoded++] = cert;
    }

    chain_arr = CFArrayCreate(NULL, chain_refs, (cf_index_t)chain_count, &kCFTypeArrayCallBacks);
    if (chain_arr == NULL) {
        status = ERR_SEC_ALLOCATE;
        goto cleanup;
    }

    name_ref = CFStringCreateWithBytes(
        NULL, name_ptr, (cf_index_t)name_len, CF_STRING_ENCODING_UTF8, 0);
    if (name_ref == NULL) {
        status = ERR_SEC_ALLOCATE;
        goto cleanup;
    }

    policy_ref = SecPolicyCreateSSL(1, name_ref);
    if (policy_ref == NULL) {
        status = ERR_SEC_INTERNAL_COMPONENT;
        goto cleanup;
    }

    os_status_t os = SecTrustCreateWithCertificates(chain_arr, policy_ref, &trust);
    if (os != 0) {
        status = os;
        goto cleanup;
    }
    if (trust == NULL) {
        status = ERR_SEC_INTERNAL_COMPONENT;
        goto cleanup;
    }

    date_ref = CFDateCreate(NULL, cf_absolute_time);
    if (date_ref == NULL) {
        status = ERR_SEC_ALLOCATE;
        goto cleanup;
    }
    os = SecTrustSetVerifyDate(trust, date_ref);
    if (os != 0) {
        status = os;
        goto cleanup;
    }

    os = SecTrustSetNetworkFetchAllowed(trust, 0);
    if (os != 0) {
        status = os;
        goto cleanup;
    }

    if (anchors_only != 0) {
        for (size_t i = 0; i < anchor_count; i++) {
            cf_ref_t cert = decode_cert(anchor_ptrs[i], anchor_lens[i], &status);
            if (cert == NULL) {
                goto cleanup;
            }
            anchor_refs[anchor_decoded++] = cert;
        }
        anchor_arr = CFArrayCreate(
            NULL,
            anchor_count > 0 ? anchor_refs : NULL,
            (cf_index_t)anchor_count,
            &kCFTypeArrayCallBacks);
        if (anchor_arr == NULL) {
            status = ERR_SEC_ALLOCATE;
            goto cleanup;
        }
        os = SecTrustSetAnchorCertificates(trust, anchor_arr);
        if (os != 0) {
            status = os;
            goto cleanup;
        }
        os = SecTrustSetAnchorCertificatesOnly(trust, 1);
        if (os != 0) {
            status = os;
            goto cleanup;
        }
    }

    bool accepted = SecTrustEvaluateWithError(trust, &error);
    if (accepted) {
        result = HS_TRUST_OK;
        status = 0;
        goto cleanup;
    }
    if (error == NULL) {
        status = ERR_SEC_INTERNAL_COMPONENT;
        goto cleanup;
    }
    status = (int64_t)CFErrorGetCode(error);
    result = map_error(status);

cleanup:
    release_if(error);
    release_if(anchor_arr);
    for (size_t i = 0; i < anchor_decoded; i++) {
        CFRelease(anchor_refs[i]);
    }
    release_if(date_ref);
    release_if(trust);
    release_if(policy_ref);
    release_if(name_ref);
    release_if(chain_arr);
    for (size_t i = 0; i < chain_decoded; i++) {
        CFRelease(chain_refs[i]);
    }
    if (out_status != NULL) {
        *out_status = status;
    }
    return result;
}
