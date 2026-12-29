#define _POSIX_C_SOURCE 200809L

#include <aws/auth/auth.h>
#include <aws/auth/credentials.h>
#include <aws/auth/private/aws_signing.h>
#include <aws/auth/signable.h>
#include <aws/auth/signing.h>
#include <aws/auth/signing_config.h>
#include <aws/auth/signing_result.h>
#include <aws/cal/cal.h>
#include <aws/common/allocator.h>
#include <aws/common/array_list.h>
#include <aws/common/byte_buf.h>
#include <aws/common/date_time.h>
#include <aws/common/string.h>
#include <aws/http/http.h>
#include <aws/http/request_response.h>

#include <openssl/sha.h>

#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

typedef struct {
    char *name;
    size_t name_len;
    char *value;
    size_t value_len;
} RawHeader;

typedef struct {
    uint64_t timestamp_ms;
    uint64_t expires;
    uint8_t payload_mode;
    uint8_t flags;
    uint8_t payload_sha256[32];
    char *method;
    size_t method_len;
    char *origin;
    size_t origin_len;
    char *uri;
    size_t uri_len;
    char *query;
    size_t query_len;
    char *region;
    size_t region_len;
    char *service;
    size_t service_len;
    char *access_key;
    size_t access_key_len;
    char *secret_key;
    size_t secret_key_len;
    char *token;
    size_t token_len;
    uint16_t header_count;
    RawHeader *headers;
} PackReq;

typedef struct {
    uint32_t kind;
    uint32_t count;
    PackReq *reqs;
    uint8_t *raw;
} Pack;

static uint16_t read_u16(const uint8_t **p, const uint8_t *end) {
    if ((size_t)(end - *p) < 2) {
        fprintf(stderr, "truncated pack u16\n");
        exit(1);
    }
    uint16_t v = (uint16_t)(*p)[0] | ((uint16_t)(*p)[1] << 8);
    *p += 2;
    return v;
}

static uint32_t read_u32(const uint8_t **p, const uint8_t *end) {
    if ((size_t)(end - *p) < 4) {
        fprintf(stderr, "truncated pack u32\n");
        exit(1);
    }
    uint32_t v = (uint32_t)(*p)[0] | ((uint32_t)(*p)[1] << 8) | ((uint32_t)(*p)[2] << 16) | ((uint32_t)(*p)[3] << 24);
    *p += 4;
    return v;
}

static uint64_t read_u64(const uint8_t **p, const uint8_t *end) {
    uint64_t lo = read_u32(p, end);
    uint64_t hi = read_u32(p, end);
    return lo | (hi << 32);
}

static void read_str(const uint8_t **p, const uint8_t *end, char **out, size_t *out_len) {
    uint16_t n = read_u16(p, end);
    if ((size_t)(end - *p) < n) {
        fprintf(stderr, "truncated pack str\n");
        exit(1);
    }
    char *s = (char *)malloc((size_t)n + 1);
    if (!s) {
        fprintf(stderr, "oom\n");
        exit(1);
    }
    if (n) memcpy(s, *p, n);
    s[n] = '\0';
    *p += n;
    *out = s;
    *out_len = n;
}

static Pack load_pack(const char *path) {
    FILE *f = fopen(path, "rb");
    if (!f) {
        perror(path);
        exit(1);
    }
    fseek(f, 0, SEEK_END);
    long sz = ftell(f);
    fseek(f, 0, SEEK_SET);
    if (sz < 20) {
        fprintf(stderr, "pack too small: %s\n", path);
        exit(1);
    }
    uint8_t *raw = (uint8_t *)malloc((size_t)sz);
    if (!raw || fread(raw, 1, (size_t)sz, f) != (size_t)sz) {
        fprintf(stderr, "read failed: %s\n", path);
        exit(1);
    }
    fclose(f);

    if (memcmp(raw, "SIG4PACK", 8) != 0) {
        fprintf(stderr, "bad magic: %s\n", path);
        exit(1);
    }
    const uint8_t *p = raw + 8;
    const uint8_t *end = raw + sz;
    uint32_t version = read_u32(&p, end);
    if (version != 1) {
        fprintf(stderr, "unsupported version %u\n", version);
        exit(1);
    }
    Pack pack;
    pack.raw = raw;
    pack.kind = read_u32(&p, end);
    pack.count = read_u32(&p, end);
    pack.reqs = (PackReq *)calloc(pack.count, sizeof(PackReq));
    for (uint32_t i = 0; i < pack.count; i++) {
        PackReq *r = &pack.reqs[i];
        r->timestamp_ms = read_u64(&p, end);
        r->expires = read_u64(&p, end);
        if ((size_t)(end - p) < 34) {
            fprintf(stderr, "truncated req\n");
            exit(1);
        }
        r->payload_mode = *p++;
        r->flags = *p++;
        memcpy(r->payload_sha256, p, 32);
        p += 32;
        read_str(&p, end, &r->method, &r->method_len);
        read_str(&p, end, &r->origin, &r->origin_len);
        read_str(&p, end, &r->uri, &r->uri_len);
        read_str(&p, end, &r->query, &r->query_len);
        read_str(&p, end, &r->region, &r->region_len);
        read_str(&p, end, &r->service, &r->service_len);
        read_str(&p, end, &r->access_key, &r->access_key_len);
        read_str(&p, end, &r->secret_key, &r->secret_key_len);
        read_str(&p, end, &r->token, &r->token_len);
        r->header_count = read_u16(&p, end);
        r->headers = (RawHeader *)calloc(r->header_count, sizeof(RawHeader));
        for (uint16_t h = 0; h < r->header_count; h++) {
            read_str(&p, end, &r->headers[h].name, &r->headers[h].name_len);
            read_str(&p, end, &r->headers[h].value, &r->headers[h].value_len);
        }
    }
    return pack;
}

static void free_pack(Pack *pack) {
    for (uint32_t i = 0; i < pack->count; i++) {
        PackReq *r = &pack->reqs[i];
        free(r->method);
        free(r->origin);
        free(r->uri);
        free(r->query);
        free(r->region);
        free(r->service);
        free(r->access_key);
        free(r->secret_key);
        free(r->token);
        for (uint16_t h = 0; h < r->header_count; h++) {
            free(r->headers[h].name);
            free(r->headers[h].value);
        }
        free(r->headers);
    }
    free(pack->reqs);
    free(pack->raw);
}

static void hex_lower(const uint8_t *in, size_t n, char *out) {
    static const char H[] = "0123456789abcdef";
    for (size_t i = 0; i < n; i++) {
        out[2 * i] = H[in[i] >> 4];
        out[2 * i + 1] = H[in[i] & 0xf];
    }
    out[2 * n] = '\0';
}

static void perf_toggle(const char *ctl_path, const char *ack_path, const char *cmd) {
    if (!ctl_path || !ack_path) return;
    int fd = open(ctl_path, O_WRONLY);
    if (fd < 0) {
        perror("open perf.ctl");
        exit(1);
    }
    size_t len = strlen(cmd);
    if (write(fd, cmd, len) != (ssize_t)len) {
        perror("write perf.ctl");
        exit(1);
    }
    close(fd);
    fd = open(ack_path, O_RDONLY);
    if (fd < 0) {
        perror("open perf.ack");
        exit(1);
    }
    char ack[8];
    size_t got = 0;
    while (got < 5) {
        ssize_t n = read(fd, ack + got, 5 - got);
        if (n <= 0) {
            fprintf(stderr, "perf.ack failed\n");
            exit(1);
        }
        got += (size_t)n;
    }
    close(fd);
    if (memcmp(ack, "ack\n\0", 5) != 0) {
        fprintf(stderr, "perf did not ack\n");
        exit(1);
    }
}

static uint64_t now_ns(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000000ULL + (uint64_t)ts.tv_nsec;
}

typedef struct {
    struct aws_allocator *base;
    uint64_t alloc_count;
    uint64_t alloc_bytes;
} CountAllocImpl;

static void *count_mem_acquire(struct aws_allocator *alloc, size_t size) {
    CountAllocImpl *impl = (CountAllocImpl *)alloc->impl;
    impl->alloc_count++;
    impl->alloc_bytes += size;
    return impl->base->mem_acquire(impl->base, size);
}

static void count_mem_release(struct aws_allocator *alloc, void *ptr) {
    CountAllocImpl *impl = (CountAllocImpl *)alloc->impl;
    impl->base->mem_release(impl->base, ptr);
}

static void *count_mem_realloc(struct aws_allocator *alloc, void *oldptr, size_t oldsize, size_t newsize) {
    CountAllocImpl *impl = (CountAllocImpl *)alloc->impl;
    impl->alloc_count++;
    impl->alloc_bytes += newsize;
    return impl->base->mem_realloc(impl->base, oldptr, oldsize, newsize);
}

static void *count_mem_calloc(struct aws_allocator *alloc, size_t num, size_t size) {
    CountAllocImpl *impl = (CountAllocImpl *)alloc->impl;
    impl->alloc_count++;
    impl->alloc_bytes += num * size;
    return impl->base->mem_calloc(impl->base, num, size);
}

typedef struct {
    struct aws_http_message *msg;
    struct aws_credentials *creds;
    struct aws_signing_config_aws config;
    char body_hash_hex[65];
    char *origin;
    size_t origin_len;
    char *uri;
    size_t uri_len;
    char *query;
    size_t query_len;
} PreparedReq;

typedef struct {
    uint8_t *buf;
    size_t len;
    size_t cap;
    int err;
    const PreparedReq *prep;
} OutSlot;

static void slot_write(OutSlot *slot, const void *src, size_t n) {
    if (slot->len + n > slot->cap) {
        fprintf(stderr, "out slot overflow: %zu + %zu > %zu\n", slot->len, n, slot->cap);
        exit(1);
    }
    if (n) memcpy(slot->buf + slot->len, src, n);
    slot->len += n;
}

static void on_sign_header_complete(struct aws_signing_result *result, int error_code, void *userdata) {
    OutSlot *slot = (OutSlot *)userdata;
    slot->err = error_code;
    if (error_code != AWS_ERROR_SUCCESS || !result) return;
    struct aws_array_list *headers = NULL;
    aws_signing_result_get_property_list(result, g_aws_http_headers_property_list_name, &headers);
    if (!headers) {
        slot->err = AWS_ERROR_UNKNOWN;
        return;
    }
    size_t n = aws_array_list_length(headers);
    for (size_t i = 0; i < n; i++) {
        struct aws_signing_result_property prop;
        aws_array_list_get_at(headers, &prop, i);
        if (prop.name && aws_string_eq_c_str_ignore_case(prop.name, "Authorization")) {
            slot->len = 0;
            slot_write(slot, prop.value->bytes, prop.value->len);
            return;
        }
    }
    slot->err = AWS_ERROR_UNKNOWN;
}

static const struct aws_string *find_param(struct aws_array_list *params, const char *name) {
    size_t n = aws_array_list_length(params);
    for (size_t i = 0; i < n; i++) {
        struct aws_signing_result_property prop;
        aws_array_list_get_at(params, &prop, i);
        if (prop.name && aws_string_eq_c_str(prop.name, name)) {
            return prop.value;
        }
    }
    return NULL;
}

static void on_presign_complete(struct aws_signing_result *result, int error_code, void *userdata) {
    OutSlot *slot = (OutSlot *)userdata;
    slot->err = error_code;
    if (error_code != AWS_ERROR_SUCCESS || !result) return;
    struct aws_array_list *params = NULL;
    aws_signing_result_get_property_list(result, g_aws_http_query_params_property_list_name, &params);
    if (!params) {
        slot->err = AWS_ERROR_UNKNOWN;
        return;
    }
    const struct aws_string *alg = find_param(params, "X-Amz-Algorithm");
    const struct aws_string *cred = find_param(params, "X-Amz-Credential");
    const struct aws_string *date = find_param(params, "X-Amz-Date");
    const struct aws_string *exp = find_param(params, "X-Amz-Expires");
    const struct aws_string *tok = find_param(params, "X-Amz-Security-Token");
    const struct aws_string *sh = find_param(params, "X-Amz-SignedHeaders");
    const struct aws_string *sig = find_param(params, "X-Amz-Signature");
    if (!alg || !cred || !date || !exp || !sh || !sig) {
        slot->err = AWS_ERROR_UNKNOWN;
        return;
    }
    const PreparedReq *pr = slot->prep;
    slot->len = 0;
    slot_write(slot, pr->origin, pr->origin_len);
    slot_write(slot, pr->uri, pr->uri_len);
    slot_write(slot, "?X-Amz-Algorithm=", 17);
    slot_write(slot, alg->bytes, alg->len);
    slot_write(slot, "&X-Amz-Credential=", 18);
    slot_write(slot, cred->bytes, cred->len);
    slot_write(slot, "&X-Amz-Date=", 12);
    slot_write(slot, date->bytes, date->len);
    slot_write(slot, "&X-Amz-Expires=", 15);
    slot_write(slot, exp->bytes, exp->len);
    if (tok) {
        slot_write(slot, "&X-Amz-Security-Token=", 22);
        slot_write(slot, tok->bytes, tok->len);
    }
    slot_write(slot, "&X-Amz-SignedHeaders=", 21);
    slot_write(slot, sh->bytes, sh->len);
    if (pr->query_len > 0) {
        slot_write(slot, "&", 1);
        slot_write(slot, pr->query, pr->query_len);
    }
    slot_write(slot, "&X-Amz-Signature=", 17);
    slot_write(slot, sig->bytes, sig->len);
}

static PreparedReq *prepare_requests(struct aws_allocator *alloc, const Pack *pack, int is_presign) {
    PreparedReq *preps = (PreparedReq *)calloc(pack->count, sizeof(PreparedReq));
    for (uint32_t i = 0; i < pack->count; i++) {
        const PackReq *r = &pack->reqs[i];
        PreparedReq *pr = &preps[i];
        pr->origin = r->origin;
        pr->origin_len = r->origin_len;
        pr->uri = r->uri;
        pr->uri_len = r->uri_len;
        pr->query = r->query;
        pr->query_len = r->query_len;

        pr->msg = aws_http_message_new_request(alloc);
        aws_http_message_set_request_method(pr->msg, aws_byte_cursor_from_array(r->method, r->method_len));
        size_t full_path_len = r->uri_len + (r->query_len ? (1 + r->query_len) : 0);
        char *full_path = (char *)malloc(full_path_len + 1);
        memcpy(full_path, r->uri, r->uri_len);
        if (r->query_len) {
            full_path[r->uri_len] = '?';
            memcpy(full_path + r->uri_len + 1, r->query, r->query_len);
        }
        full_path[full_path_len] = '\0';
        aws_http_message_set_request_path(pr->msg, aws_byte_cursor_from_array(full_path, full_path_len));
        free(full_path);

        if (is_presign) {
            /* Extract host from origin ("https://..." or "http://...") */
            const char *host = r->origin;
            if (strncmp(host, "https://", 8) == 0) host += 8;
            else if (strncmp(host, "http://", 7) == 0) host += 7;
            struct aws_http_header hh = {
                .name = aws_byte_cursor_from_c_str("host"),
                .value = aws_byte_cursor_from_c_str(host),
            };
            aws_http_message_add_header(pr->msg, hh);
        }
        for (uint16_t h = 0; h < r->header_count; h++) {
            struct aws_http_header hh = {
                .name = aws_byte_cursor_from_array(r->headers[h].name, r->headers[h].name_len),
                .value = aws_byte_cursor_from_array(r->headers[h].value, r->headers[h].value_len),
            };
            aws_http_message_add_header(pr->msg, hh);
        }

        struct aws_byte_cursor ak = aws_byte_cursor_from_array(r->access_key, r->access_key_len);
        struct aws_byte_cursor sk = aws_byte_cursor_from_array(r->secret_key, r->secret_key_len);
        struct aws_byte_cursor tk = aws_byte_cursor_from_array(r->token, r->token_len);
        pr->creds = aws_credentials_new(alloc, ak, sk, tk, UINT64_MAX);

        AWS_ZERO_STRUCT(pr->config);
        pr->config.config_type = AWS_SIGNING_CONFIG_AWS;
        pr->config.algorithm = AWS_SIGNING_ALGORITHM_V4;
        pr->config.signature_type = is_presign ? AWS_ST_HTTP_REQUEST_QUERY_PARAMS : AWS_ST_HTTP_REQUEST_HEADERS;
        pr->config.region = aws_byte_cursor_from_array(r->region, r->region_len);
        pr->config.service = aws_byte_cursor_from_array(r->service, r->service_len);
        aws_date_time_init_epoch_millis(&pr->config.date, r->timestamp_ms);
        /* S3 rules: already-encoded path, no double encoding, no normalization */
        pr->config.flags.use_double_uri_encode = 0;
        pr->config.flags.should_normalize_uri_path = 0;
        pr->config.flags.omit_session_token = 0;
        pr->config.credentials = pr->creds;
        if (is_presign) {
            pr->config.signed_body_value = g_aws_signed_body_value_unsigned_payload;
            pr->config.signed_body_header = AWS_SBHT_NONE;
            pr->config.expiration_in_seconds = r->expires;
        } else {
            if (r->payload_mode == 0) {
                hex_lower(r->payload_sha256, 32, pr->body_hash_hex);
                pr->config.signed_body_value = aws_byte_cursor_from_array(pr->body_hash_hex, 64);
            } else {
                pr->config.signed_body_value = g_aws_signed_body_value_unsigned_payload;
            }
            pr->config.signed_body_header = (r->flags & 4) ? AWS_SBHT_X_AMZ_CONTENT_SHA256 : AWS_SBHT_NONE;
        }
    }
    return preps;
}

static void free_prepared(PreparedReq *preps, uint32_t count) {
    for (uint32_t i = 0; i < count; i++) {
        aws_credentials_release(preps[i].creds);
        aws_http_message_release(preps[i].msg);
    }
    free(preps);
}

static int run_canon_one(struct aws_allocator *alloc, const PreparedReq *pr, OutSlot *slot, int include_dump) {
    struct aws_signable *signable = aws_signable_new_http_request(alloc, pr->msg);
    if (!signable) return -1;
    struct aws_signing_state_aws *st = aws_signing_state_new(alloc, &pr->config, signable, NULL, NULL);
    if (!st) {
        aws_signable_destroy(signable);
        return -1;
    }
    int rc = aws_signing_build_canonical_request(st);
    if (rc == AWS_OP_SUCCESS) {
        rc = aws_signing_build_string_to_sign(st);
    }
    if (rc == AWS_OP_SUCCESS) {
        slot->len = 0;
        if (include_dump) {
            slot_write(slot, "===CR===\n", 9);
            slot_write(slot, st->canonical_request.buffer, st->canonical_request.len);
            slot_write(slot, "\n===SH===\n", 10);
            slot_write(slot, st->signed_headers.buffer, st->signed_headers.len);
            slot_write(slot, "\n===STS===\n", 11);
        }
        slot_write(slot, st->string_to_sign.buffer, st->string_to_sign.len);
        if (include_dump) {
            slot_write(slot, "\n", 1);
        }
    }
    aws_signing_state_destroy(st);
    aws_signable_destroy(signable);
    return rc;
}

static int run_sign_one(struct aws_allocator *alloc, const PreparedReq *pr, OutSlot *slot, int is_presign) {
    struct aws_signable *signable = aws_signable_new_http_request(alloc, pr->msg);
    if (!signable) return -1;
    slot->err = AWS_ERROR_UNKNOWN;
    slot->prep = pr;
    int rc = aws_sign_request_aws(
        alloc,
        signable,
        (const struct aws_signing_config_base *)&pr->config,
        is_presign ? on_presign_complete : on_sign_header_complete,
        slot);
    aws_signable_destroy(signable);
    if (rc != AWS_OP_SUCCESS || slot->err != AWS_ERROR_SUCCESS) {
        return -1;
    }
    return 0;
}

int main(int argc, char **argv) {
    if (argc < 4) {
        fprintf(stderr, "usage: peer <run|dump|allocs> <canon|sign-cold|presign-cold> <pack> [rounds] [--perf-fifo ctl ack]\n");
        return 2;
    }
    const char *cmd = argv[1];
    const char *mode = argv[2];
    const char *pack_path = argv[3];
    uint64_t rounds = 1;
    const char *ctl_path = NULL;
    const char *ack_path = NULL;

    int is_canon = strcmp(mode, "canon") == 0;
    int is_sign_cold = strcmp(mode, "sign-cold") == 0;
    int is_presign_cold = strcmp(mode, "presign-cold") == 0;
    if (!is_canon && !is_sign_cold && !is_presign_cold) {
        fprintf(stderr, "unknown mode: %s\n", mode);
        return 2;
    }

    int argi = 4;
    if (strcmp(cmd, "run") == 0) {
        if (argi >= argc) {
            fprintf(stderr, "missing rounds\n");
            return 2;
        }
        rounds = strtoull(argv[argi++], NULL, 10);
    }
    while (argi < argc) {
        if (strcmp(argv[argi], "--perf-fifo") == 0 && argi + 2 < argc) {
            ctl_path = argv[argi + 1];
            ack_path = argv[argi + 2];
            argi += 3;
        } else {
            fprintf(stderr, "unknown arg: %s\n", argv[argi]);
            return 2;
        }
    }

    struct aws_allocator *base_alloc = aws_default_allocator();
    aws_auth_library_init(base_alloc);

    Pack pack = load_pack(pack_path);
    PreparedReq *preps = prepare_requests(base_alloc, &pack, is_presign_cold);

    const size_t slot_cap = 16384;
    uint8_t *slot_mem = (uint8_t *)malloc((size_t)pack.count * slot_cap);
    OutSlot *slots = (OutSlot *)calloc(pack.count, sizeof(OutSlot));
    for (uint32_t i = 0; i < pack.count; i++) {
        slots[i].buf = slot_mem + (size_t)i * slot_cap;
        slots[i].cap = slot_cap;
        slots[i].prep = &preps[i];
    }

    if (strcmp(cmd, "dump") == 0) {
        for (uint32_t i = 0; i < pack.count; i++) {
            int rc = is_canon ? run_canon_one(base_alloc, &preps[i], &slots[i], 1)
                              : run_sign_one(base_alloc, &preps[i], &slots[i], is_presign_cold);
            if (rc != 0) {
                fprintf(stderr, "request %u failed: %s\n", i, aws_error_debug_str(aws_last_error()));
                return 1;
            }
            fwrite(slots[i].buf, 1, slots[i].len, stdout);
            if (!is_canon) fputc('\n', stdout);
        }
    } else if (strcmp(cmd, "allocs") == 0) {
        CountAllocImpl impl = {.base = base_alloc, .alloc_count = 0, .alloc_bytes = 0};
        struct aws_allocator counting = {
            .mem_acquire = count_mem_acquire,
            .mem_release = count_mem_release,
            .mem_realloc = count_mem_realloc,
            .mem_calloc = count_mem_calloc,
            .impl = &impl,
        };
        for (uint32_t i = 0; i < pack.count; i++) {
            int rc = is_canon ? run_canon_one(&counting, &preps[i], &slots[i], 0)
                              : run_sign_one(&counting, &preps[i], &slots[i], is_presign_cold);
            if (rc != 0) {
                fprintf(stderr, "request %u failed\n", i);
                return 1;
            }
        }
        printf("{\"mode\":\"%s\",\"requests\":%u,\"allocs\":%llu,\"allocs_per_req\":%.2f,\"bytes_per_req\":%.1f}\n",
               mode, pack.count, (unsigned long long)impl.alloc_count,
               (double)impl.alloc_count / (double)pack.count,
               (double)impl.alloc_bytes / (double)pack.count);
    } else if (strcmp(cmd, "run") == 0) {
        uint64_t sink = 0;
        perf_toggle(ctl_path, ack_path, "enable\n");
        uint64_t t0 = now_ns();
        for (uint64_t r = 0; r < rounds; r++) {
            for (uint32_t i = 0; i < pack.count; i++) {
                int rc = is_canon ? run_canon_one(base_alloc, &preps[i], &slots[i], 0)
                                  : run_sign_one(base_alloc, &preps[i], &slots[i], is_presign_cold);
                if (rc != 0) {
                    fprintf(stderr, "request %u failed: %s\n", i, aws_error_debug_str(aws_last_error()));
                    return 1;
                }
                sink += slots[i].len + slots[i].buf[slots[i].len - 1];
            }
        }
        uint64_t t1 = now_ns();
        perf_toggle(ctl_path, ack_path, "disable\n");

        /* Digest outside timed window */
        SHA256_CTX sha;
        SHA256_Init(&sha);
        uint64_t total_out = 0;
        for (uint32_t i = 0; i < pack.count; i++) {
            SHA256_Update(&sha, slots[i].buf, slots[i].len);
            total_out += slots[i].len;
        }
        uint8_t digest[32];
        SHA256_Final(digest, &sha);
        char hex[65];
        hex_lower(digest, 32, hex);

        /* Prevent sink elimination */
        volatile uint64_t keep = sink;
        (void)keep;

        printf("{\"mode\":\"%s\",\"requests\":%u,\"rounds\":%llu,\"units\":%llu,\"output_bytes\":%llu,\"digest\":\"%s\",\"kernel_ns\":%llu}\n",
               mode, pack.count, (unsigned long long)rounds,
               (unsigned long long)(rounds * pack.count),
               (unsigned long long)total_out, hex,
               (unsigned long long)(t1 - t0));
    } else {
        fprintf(stderr, "unknown cmd: %s\n", cmd);
        return 2;
    }

    free(slots);
    free(slot_mem);
    free_prepared(preps, pack.count);
    free_pack(&pack);
    aws_auth_library_clean_up();
    return 0;
}
