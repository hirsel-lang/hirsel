#include "pack_runtime.h"
#include "pack_exec.h"
#include <pthread.h>
#include <stdatomic.h>

static _Atomic(const PackRuntime *) installed;

bool hpr_install(const PackRuntime *rt) {
    const PackRuntime *empty = NULL;
    return rt && rt->load && rt->release && rt->launch && rt->open && rt->admit &&
        rt->stop && rt->close && rt->stage && rt->publish && rt->abandon && rt->retire &&
        rt->unit && rt->widen && rt->give_back &&
        atomic_compare_exchange_strong(&installed, &empty, rt);
}

typedef struct Generation {
    PackImage image;
    uint64_t registration, lease;
    struct Generation *next;
} Generation;

typedef struct {
    const PackRuntime *rt;
    const HirselHostPool *pool;
    HirselPackRun *run;
    Generation *root, *head, *pending, *retired;
    uint64_t version, used, budget;
    bool prepare, started, stopping;
    pthread_mutex_t lock;
    pthread_cond_t ready;
    int status;
} Slot;

static int load(const PackRuntime *rt, uint64_t offer, enum PackKind kind,
                uint64_t scope, uint64_t epoch, uint64_t mounts, Generation **out) {
    Generation *gen = calloc(1, sizeof(*gen));
    if (!gen) return ENOMEM;
    int error = rt->load(offer, kind, &gen->image);
    if (!error && (!gen->image.owner || gen->image.scope != scope ||
                   gen->image.epoch != epoch || gen->image.mounts != mounts ||
                   ((kind == PACK_PREPARE || kind == PACK_SERVING) && !gen->image.entry))) {
        if (gen->image.owner) rt->release(gen->image.owner);
        error = EPERM;
    }
    if (error) free(gen);
    else *out = gen;
    return error;
}

static int stage(Slot *s, Generation *gen, enum PackKind kind, uint64_t lease) {
    uint64_t id = 0;
    int error = s->rt->stage(gen->image.owner, s->run, kind, s->version, lease, &id);
    if (error) return error;
    if (!id) {
        s->rt->abandon(gen->image.owner, id);
        return EINVAL;
    }
    gen->registration = id;
    gen->lease = lease;
    s->pending = gen;
    return 0;
}

static void release(Slot *s, Generation *gen) {
    s->rt->release(gen->image.owner);
    free(gen);
}

void *hpr_open(uint64_t offer, uint8_t prepare, uint64_t scope, uint64_t epoch,
               uint64_t mounts, uint64_t budget, int32_t *error, uint64_t n) {
    if (n != 1) return NULL;
    const PackRuntime *rt = atomic_load(&installed);
    *error = rt ? EINVAL : ENOTSUP;
    if (!rt || !offer || !scope || !epoch || prepare > 1) return NULL;
    Slot *s = calloc(1, sizeof(*s));
    if (!s) { *error = ENOMEM; return NULL; }
    s->rt = rt;
    s->budget = budget;
    s->prepare = prepare;
    s->status = -1;
    if ((*error = pthread_mutex_init(&s->lock, NULL))) goto fail;
    if ((*error = pthread_cond_init(&s->ready, NULL))) goto destroy_lock;
    enum PackKind kind = prepare ? PACK_PREPARE : PACK_SERVING;
    *error = load(rt, offer, kind, scope, epoch, mounts, &s->root);
    if (*error) goto destroy_ready;
    PackLaunch launch = {0};
    *error = rt->launch(s->root->image.owner, &launch);
    if (*error) goto drop_image;
    s->pool = launch.pool;
    s->run = rt->open(launch.plan, launch.execution, launch.inputs, launch.refusal);
    if (!s->run) { *error = EACCES; goto drop_image; }
    if (!prepare && (*error = stage(s, s->root, kind, 0))) {
        rt->close(s->run);
        goto drop_image;
    }
    return s;
drop_image:
    release(s, s->root);
destroy_ready:
    pthread_cond_destroy(&s->ready);
destroy_lock:
    pthread_mutex_destroy(&s->lock);
fail:
    free(s);
    return NULL;
}

static int status(Slot *s) {
    pthread_mutex_lock(&s->lock);
    int result = s->status;
    pthread_mutex_unlock(&s->lock);
    return result;
}

static void ended(uintptr_t cell, uint16_t code) {
    Slot *s = (Slot *)cell;
    pthread_mutex_lock(&s->lock);
    s->status = code;
    pthread_cond_signal(&s->ready);
    pthread_mutex_unlock(&s->lock);
}

int32_t hpr_admit_entry(void *ptr) {
    Slot *s = ptr;
    if (s->started || s->stopping || (!s->prepare && !s->head)) return EINVAL;
    if (!s->rt->admit(s->pool, s->run, s->root->image.entry, (uintptr_t)s, ended)) {
        s->stopping = true;
        return EACCES;
    }
    s->started = true;
    return 0;
}

int32_t hpr_stage(void *ptr, uint64_t offer, uint64_t head, uint64_t lease) {
    Slot *s = ptr;
    if (!s->started || s->prepare || s->stopping || status(s) >= 0) return EINVAL;
    if (head != s->version || s->pending) return EBUSY;
    if (head == UINT64_MAX) return EOVERFLOW;
    PackImage *old = &s->head->image;
    if (old->code_bytes > s->budget - s->used) return ENOSPC;
    enum PackKind kind = lease ? PACK_CANDIDATE : PACK_REPLACEMENT;
    Generation *gen;
    int error = load(s->rt, offer, kind, old->scope, old->epoch, old->mounts, &gen);
    if (error) return error;
    error = stage(s, gen, kind, lease);
    if (error) release(s, gen);
    return error;
}

uint64_t hpr_registration(void *ptr) {
    Slot *s = ptr;
    return s->pending ? s->pending->registration : 0;
}

int32_t hpr_publish(void *ptr, uint64_t head, uint64_t registration, uint64_t lease) {
    Slot *s = ptr;
    Generation *gen = s->pending;
    if (!gen || s->version != head || gen->registration != registration || gen->lease != lease ||
        s->stopping || status(s) >= 0) return EPERM;
    int error = s->rt->publish(gen->image.owner, registration, head, lease);
    if (error) return error;
    if (s->head) {
        s->used += s->head->image.code_bytes;
        s->head->next = s->retired;
        s->retired = s->head;
    }
    s->version++;
    s->head = gen;
    s->pending = NULL;
    return 0;
}

int32_t hpr_abandon(void *ptr, uint64_t registration) {
    Slot *s = ptr;
    Generation *gen = s->pending;
    if (!gen || gen->registration != registration) return EPERM;
    s->rt->abandon(gen->image.owner, registration);
    s->pending = NULL;
    if (gen != s->root) release(s, gen);
    else s->stopping = true;
    return 0;
}

int32_t hpr_request_stop(void *ptr, uint8_t force) {
    Slot *s = ptr;
    if (!s->started || status(s) >= 0) return ECHILD;
    if (!s->rt->stop(s->run, force != 0)) return EALREADY;
    s->stopping = true;
    return 0;
}

static int reclaim(Slot *s, bool wait) {
    Generation **link = &s->retired;
    while (*link) {
        Generation *gen = *link;
        int error = s->rt->retire(gen->image.owner, gen->registration, wait);
        if (!wait && error == EBUSY) {
            link = &gen->next;
            continue;
        }
        if (error) return error;
        *link = gen->next;
        s->used -= gen->image.code_bytes;
        // The root factory pin also covers every helper of the execution.
        if (gen != s->root) release(s, gen);
    }
    return 0;
}

int32_t hpr_collect(void *ptr, uint64_t *info, uint64_t n) {
    if (n != 4) return EINVAL;
    Slot *s = ptr;
    int error = reclaim(s, false);
    if (error) return error;
    int code = status(s);
    info[0] = s->version;
    info[1] = s->used;
    info[2] = code >= 0;
    info[3] = code < 0 ? 0 : code;
    return 0;
}

void hpr_retire(void *ptr) {
    Slot *s = ptr;
    if (s->pending) hpr_abandon(s, s->pending->registration);
    if (s->started && status(s) < 0) {
        s->rt->stop(s->run, true);
        pthread_mutex_lock(&s->lock);
        while (s->status < 0) pthread_cond_wait(&s->ready, &s->lock);
        pthread_mutex_unlock(&s->lock);
    }
    if (s->head) {
        s->head->next = s->retired;
        s->retired = s->head;
        s->used += s->head->image.code_bytes;
    }
    if (reclaim(s, true)) abort();
    s->rt->close(s->run);
    release(s, s->root);
    pthread_cond_destroy(&s->ready);
    pthread_mutex_destroy(&s->lock);
    free(s);
}

static int resize(uint64_t bytes, uint64_t ceiling, bool grow, uint64_t *room, uint64_t n) {
    const PackRuntime *rt = atomic_load(&installed);
    if (!rt || n != 1) return 0;
    uint64_t limit;
    HirselCoreContext *ctx = rt->unit(&limit);
    if (!ctx || (grow && ceiling != limit)) return 0;
    HirselCoreResize r = grow ? rt->widen(ctx, bytes, ceiling) : rt->give_back(ctx, bytes);
    *room = r.available;
    return r.admitted ? 1 : 2;
}

int32_t hpr_widen_unit_root(uint64_t bytes, uint64_t ceiling, uint64_t *room, uint64_t n) {
    return resize(bytes, ceiling, true, room, n);
}

int32_t hpr_give_back_unit_root(uint64_t bytes, uint64_t *room, uint64_t n) {
    return resize(bytes, 0, false, room, n);
}
