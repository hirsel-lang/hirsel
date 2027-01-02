#define _GNU_SOURCE
#include "hirsel_rt.h"
#include "fixture.h"
#include <assert.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>

unsigned launches, stops, opens, closes, send_attempts;
int refuse_launch, allocate_send;
uint64_t last_sequence, guest_bytes;
_Atomic uint64_t host_blocks, host_limit = UINT64_MAX, host_refuse_at;
static HirselCoreContext *root;

void *__real_calloc(size_t count, size_t size);
void __real_free(void *p);
void *__wrap_calloc(size_t count, size_t size);
void __wrap_free(void *p);

void *__wrap_calloc(size_t count, size_t size) {
    uint64_t left = host_refuse_at;
    while (left && !atomic_compare_exchange_weak(&host_refuse_at, &left, left - 1)) {}
    if (left == 1 || count * size >= host_limit) return NULL;
    void *p = __real_calloc(count, size);
    if (p) ++host_blocks;
    return p;
}

void __wrap_free(void *p) {
    if (p) assert(host_blocks--);
    __real_free(p);
}

static void allocate_guest(void) {
    host_limit = 0;
    (void)hirsel_core_alloc(root, NULL, guest_bytes, 8, guest_bytes, false, 0);
    assert(!"refused guest allocation returned");
}
static enum image current;
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t changed = PTHREAD_COND_INITIALIZER;
static int holding, admitted;

void hold_send(void) {
    assert(!pthread_mutex_lock(&lock));
    holding = 1;
    admitted = 0;
    assert(!pthread_mutex_unlock(&lock));
}

void await_send(void) {
    assert(!pthread_mutex_lock(&lock));
    while (!admitted) assert(!pthread_cond_wait(&changed, &lock));
    assert(!pthread_mutex_unlock(&lock));
}

void release_send(void) {
    assert(!pthread_mutex_lock(&lock));
    holding = 0;
    assert(!pthread_cond_signal(&changed));
    assert(!pthread_mutex_unlock(&lock));
}

static int dial(void *state, uint64_t id, uint8_t *token, uint64_t len) {
    assert(state == &current && id);
    if (len) {
        assert(len == 4096 && !memcmp(token, "Bearer ", 7));
        for (size_t i = 7; i < len; ++i) assert(token[i] == 't');
    }
    ++opens;
    return 0;
}

static int respond(void *state, uint64_t id, uint8_t *data, uint64_t n,
                   HirselEmbedBuffer *out, uint64_t sequence) {
    assert(state == &current && id && n <= out->cap && out->cap == FRAME);
    ++send_attempts;
    last_sequence = sequence;
    assert(!pthread_mutex_lock(&lock));
    if (holding) {
        admitted = 1;
        assert(!pthread_cond_signal(&changed));
        while (holding) assert(!pthread_cond_wait(&changed, &lock));
    }
    assert(!pthread_mutex_unlock(&lock));
    if (guest_bytes) allocate_guest();
    if (allocate_send) {
        void *copy = calloc(1, n);
        if (!copy) return 11;
        memcpy(copy, data, n);
        memcpy(out->data, copy, n);
        free(copy);
    } else if (n) {
        memcpy(out->data, data, n);
    }
    out->len = n;
    return 0;
}

static void hangup(void *state, uint64_t id) {
    assert(state == &current && id && closes < opens);
    ++closes;
}

static void stop(void *state) {
    assert(state == &current && closes == opens && stops < launches);
    ++stops;
}

void assert_idle(void) {
    assert(launches == stops && opens == closes && !hirsel_embed_harness_live_fibers());
}

static void directory_io(HirselCoreContext *ctx, const uint64_t *handles) {
    HirselCoreBuffer target;
    hirsel_core_launch_target(ctx, &target);
    assert(target.len == 24 && !memcmp(target.data, "x86_64-unknown-linux-gnu", 24));
    HirselCoreBuffer name = {(uint8_t *)"state.bin", 9, 0};
    assert(hirsel_core_host_op(ctx, 0, handles[1], &name, 1, 0).error.tag == 2);
    HirselCoreHostOutcome src = hirsel_core_host_op(ctx, 0, handles[1], &name, 0, 0);
    uint8_t raw[32];
    HirselCoreBuffer data = {raw, 0, sizeof raw};
    assert(!src.error.tag && src.value);
    assert(!hirsel_core_host_op(ctx, 1, src.value, &data, 0, 0).error.tag);
    assert(data.len == 11 && !memcmp(raw, "pinned-root", 11));
    assert(!hirsel_core_host_op(ctx, 3, src.value, NULL, 0, 0).error.tag);
    name = (HirselCoreBuffer){(uint8_t *)"tmp.bin", 7, 0};
    HirselCoreHostOutcome dst = hirsel_core_host_op(ctx, 0, handles[2], &name, 1, 0);
    assert(!dst.error.tag && dst.value);
    assert(hirsel_core_host_op(ctx, 2, dst.value, &data, 0, 0).written == data.len);
    assert(!hirsel_core_host_op(ctx, 16, dst.value, NULL, 0, 0).error.tag);
    assert(!hirsel_core_host_op(ctx, 3, dst.value, NULL, 0, 0).error.tag);
}

static uint8_t enter(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    assert(ctx && cfg->state && hirsel_embed_harness_live_fibers() == 1);
    ++launches;
    if (current == DIRECTORIES) {
        assert(cfg->grants_len == 3);
        directory_io(ctx, cfg->grants);
    } else if (current == ARGS) {
        assert(cfg->grants_len == 1);
        uint64_t handle = cfg->grants[0];
        assert(hirsel_core_args_len(ctx, handle) == 1);
        const HirselCoreBuffer *arg = hirsel_core_args_get(ctx, handle, 0);
        assert(arg && arg->len == 4097 && arg->data[0] == 'x' && arg->data[4096] == 'x');
    }
    *(HirselEmbedTransport *)cfg->state = (HirselEmbedTransport){FRAME, &current, dial, respond, hangup, stop};
    root = ctx;
    if (guest_bytes) allocate_guest();
    if (refuse_launch) {
        out->kind = 2;
        out->exit = 1;
    }
    return 0;
}

unsigned ordinary_calls;

static uint8_t ordinary(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    assert(ctx && cfg->state && hirsel_embed_harness_live_fibers() == 1);
    ++ordinary_calls;
    if (refuse_launch) {
        out->kind = 2;
        out->exit = 1;
    }
    return 0;
}

int run_archive(void *cfg, void *report, uint64_t place, int transport) {
    HirselCoreView json = hirsel_embed_v4_manifest();
    uint64_t generation = 99;
    int status = hirsel_embed_archive_start((uintptr_t)cfg, (uintptr_t)&generation, (uintptr_t)report,
        (uintptr_t)json.data, json.len, 0, 0, PLACE_BYTES, 0, 0, 0, 0, place, 0, 0, 0, 0,
        transport ? enter : ordinary, 0);
    assert(!generation);
    return status;
}

void install_image(enum image image, uint8_t fingerprint[32]) {
    uint8_t json[] = "{\"entries\":[],\"tables\":[],\"version\":2}";
    uint8_t target[] = "x86_64-unknown-linux-gnu";
    HirselCoreEntryRequirement rows[] = {{0, 0}, {0, 1}, {0, 2}};
    HirselCoreView names[] = {{(const uint8_t *)"store", 5}, {(const uint8_t *)"data", 4}, {(const uint8_t *)"cache", 5}};
    HirselCoreOsConfig os = {.root_limit = PLACE_BYTES, .target = {target, sizeof target - 1}};
    if (image != ECHO) {
        os.parameters = rows;
        os.parameters_len = image == ARGS ? 1 : 3;
        if (image == ARGS) rows[0].kind = 10;
    }
    current = image;
    hirsel_embed_harness_measure_fibers(1);
    assert(!hirsel_embed_harness_manifest_fp(json, sizeof json - 1, fingerprint));
    assert(!__hirsel_default_embed(NULL, &os, names, NULL, enter, json, sizeof json - 1, 0));
    memset(json, 0, sizeof json);
}
