#include "pack_runtime.h"
#include "pack_exec.h"
#include <pthread.h>
#include <sys/random.h>
#include <signal.h>
#include <sys/time.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include "platform.h"
#ifdef __APPLE__
#include <sys/event.h>
#else
#include <sys/prctl.h>
#endif

#include "place.h"
typedef struct { uint64_t lock, active; } Slot;
extern long hirsel_core_slot_map(Record *, const uint8_t *, size_t, size_t);
extern Record *hirsel_core_slot_swap(Slot *, Record *);
extern Record *hirsel_core_slot_pin(Slot *);
extern uint64_t hirsel_core_slot_call(Record *);
extern void hirsel_core_slot_release(Record *);
extern long hirsel_core_slot_reclaim(Slot *, Record *);

extern uint64_t hirsel_core_pool_register(uintptr_t, size_t, uintptr_t, size_t, int, const uint8_t *);
extern uint64_t hirsel_core_pool_pin_data(const uint8_t *, size_t);
extern void hirsel_core_pool_unpin(uint64_t);
typedef struct HirselPackRun Run;
typedef struct Image Image;
typedef struct Pin Pin;
typedef struct Request Request;
typedef struct Group Group;
typedef struct Escape Escape;

struct HirselPackPlan {
    enum PackKind kind;
    uint64_t scope, epoch, mounts;
    uint8_t binding[64];
};
struct HirselPackExecution { uint64_t id; };
struct HirselPackInputs { Image *image; HirselPackPlan *plan; HirselPackExecution *execution; };
struct HirselPackRefusal { int error; };
struct HirselHostPool {
    Run *runs;
    Image *offers;
    Group *groups;
    Escape *escapes;
    uint64_t retired, limit;
};
struct Image {
    Record code;
    uint64_t band;
    Place *place;
    HirselPackPlan plan;
    HirselPackExecution execution;
    HirselPackRefusal refusal;
    Image *next;
    Run *run;
    uint64_t registration, lease;
    bool charged, released, retired, detached;
    unsigned pins, resources, handles;
    Group *group;
};
struct Pin {
    Pin *next;
    Record *record;
    HirselCoreStringMessage cause;
    Escape *delivery;
    uint64_t id;
    bool busy;
};
struct Request {
    Request *next;
    Pin *pin, *receiver;
    Run *destination;
    uint64_t answer, input, ordinal;
    int error;
    bool done, granted;
};
struct HirselPackRun {
    HirselHostPool *host;
    HirselCoreEntry entry;
    uintptr_t cell;
    PackEnded ended;
    uint64_t started, stopping, force, finished;
    Run *next;
    Slot slot;
    Image *root, *head, *pending;
    Pin *pins;
    Request *first, *last;
    uint64_t version, lease, incoming;
    bool ready, draining;
    uint16_t status;
    pthread_t thread;
};
_Static_assert(offsetof(Run, next) == 64 && offsetof(Run, stopping) == 40, "PackControl ABI");

typedef struct { pid_t pid; int fd; } ChildOwner;
struct Escape {
    ChildOwner child;
    Escape *next;
    Image *image;
    uint64_t id, recipient;
    const uint8_t *bytes;
    size_t length;
    bool resource, done;
    void *handle;
    int error;
};

struct Group {
    Group *next;
    uint64_t scope, users, used, tid;
    pthread_t thread;
    bool stopped, closing;
    Escape *finalize;
    HirselCoreContext *ctx;
};

static HirselHostPool pool = {.limit = 128u << 20};
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t changed = PTHREAD_COND_INITIALIZER;
static pthread_once_t once = PTHREAD_ONCE_INIT;
static bool installed;
static void install(void);

static uint64_t token(void) {
    uint64_t id;
    return !random_bytes(&id, sizeof id) ? id : 0;
}

static Run *find(uint64_t owner) {
    for (Run *r = pool.runs; r; r = r->next)
        if (r->root->execution.id == owner) return r;
    return NULL;
}

static Image *consume(uint64_t id, int kind) {
    Image **p = &pool.offers;
    while (*p && (*p)->execution.id != id) p = &(*p)->next;
    Image *image = *p;
    if (!image || (kind >= 0 && (int)image->plan.kind != kind)) return NULL;
    *p = image->next;
    return image;
}

static void reclaim_image(Image *i) {
    Slot detached = {0};
    hpr_place_free(i->place);
    if (i->registration || i->code.readers) abort();
    if (i->band) hirsel_core_pool_unpin(i->band);
    else if (hirsel_core_slot_reclaim(&detached, &i->code)) abort();
    free(i);
}

static void release(void *owner) {
    Image *i = owner;
    pthread_mutex_lock(&lock);
    i->released = true;
    if (!i->pins) reclaim_image(i);
    pthread_mutex_unlock(&lock);
}

int32_t hpr_reserve_place(uint64_t nt, uint64_t nd, uint64_t *layout, uint64_t n,
                          uint64_t *symbols, uint64_t count) {
    if (n != 3) return EINVAL;
    pthread_once(&once, install);
    if (!installed) return EBUSY;
    Image *i = calloc(1, sizeof *i);
    if (!i) return ENOMEM;
    i->execution.id = token();
    if (!i->execution.id) { free(i); return EIO; }
    int rc = hpr_place_reserve(&i->place, &i->code, nt, nd, symbols, count);
    if (rc) { free(i); return rc; }
    layout[0] = i->execution.id;
    layout[1] = i->code.text;
    layout[2] = hpr_place_data(i->place);
    pthread_mutex_lock(&lock);
    i->next = pool.offers;
    pool.offers = i;
    pthread_mutex_unlock(&lock);
    return 0;
}

int32_t hpr_offer_place(uint64_t ticket, const uint8_t *text, uint64_t nt, const uint8_t *data,
                        uint64_t nd, const uint8_t *binding, uint64_t length,
                        const uint64_t *plan, uint64_t words, const uint8_t *seed, uint64_t bytes) {
    if (words != PLAN_WORDS || length != 64) return EINVAL;
    pthread_mutex_lock(&lock);
    Image *i = pool.offers;
    while (i && i->execution.id != ticket) i = i->next;
    int rc = EACCES;
    if (i && i->place && !i->code.entry) {
        rc = hpr_place_map(&i->place, &i->code, text, nt, data, nd, plan, seed, bytes);
        if (!rc) {
            i->band = hirsel_core_pool_register(i->code.text, nt, hpr_place_data(i->place), nd,
                                               i->code.fd, binding+32);
            if (!i->band) rc = ENOMEM;
            i->plan = (HirselPackPlan){.kind=PACK_SERVING, .scope=plan[SCOPE],
                .epoch=plan[EPOCH], .mounts=plan[MOUNTS]};
            memcpy(i->plan.binding, binding, length);
        }
    }
    pthread_mutex_unlock(&lock);
    return rc;
}

void hpr_withdraw(uint64_t id) {
    pthread_mutex_lock(&lock);
    Image *i = consume(id, -1);
    pthread_mutex_unlock(&lock);
    if (i) release(i);
}

int32_t hpr_offer_leaf(const uint8_t *text, uint64_t size, uint64_t offset,
                       const uint8_t *binding, uint64_t length, uint64_t scope,
                       uint64_t epoch, uint64_t mounts, uint8_t kind, uint64_t *ids, uint64_t n) {
    if (length != 64 || n != 1 || !scope || !epoch || kind > PACK_CANDIDATE) return EINVAL;
    pthread_once(&once, install);
    if (!installed) return EBUSY;
    Image *i = calloc(1, sizeof *i);
    if (!i) return ENOMEM;
    i->plan = (HirselPackPlan){.kind=kind, .scope=scope, .epoch=epoch, .mounts=mounts};
    memcpy(i->plan.binding, binding, length);
    i->execution.id = token();
    if (!i->execution.id) { free(i); return EIO; }
    int error = -hirsel_core_slot_map(&i->code, text, size, offset);
    if (error) { free(i); return error; }
    pthread_mutex_lock(&lock);
    *ids = i->execution.id;
    i->next = pool.offers;
    pool.offers = i;
    pthread_mutex_unlock(&lock);
    return 0;
}

static uint8_t dispatch(HirselCoreContext *, const HirselCoreProcessConfig *, HirselCoreMainResult *);

static int load(uint64_t id, enum PackKind kind, PackImage *out) {
    pthread_mutex_lock(&lock);
    Image *i = consume(id, kind);
    pthread_mutex_unlock(&lock);
    if (!i) return EACCES;
    if (!i->code.entry || (i->place && !i->band)) { release(i); return EACCES; }
    *out = (PackImage){i, i->plan.scope, i->plan.epoch, i->plan.mounts, i->code.size, dispatch};
    return 0;
}

static int launch(void *owner, PackLaunch *out) {
    Image *i = owner;
    HirselPackInputs *input = malloc(sizeof *input);
    if (!input) return ENOMEM;
    *input = (HirselPackInputs){i, &i->plan, &i->execution};
    *out = (PackLaunch){&i->plan, &i->execution, input, &i->refusal, &pool};
    return 0;
}

Run *hpr_new_run(Image *i) {
    Run *r = calloc(1, sizeof *r);
    if (!r) return NULL;
    r->host = &pool;
    r->entry = dispatch;
    r->root = i;
    pthread_mutex_lock(&lock);
    r->next = pool.runs;
    pool.runs = r;
    pthread_mutex_unlock(&lock);
    return r;
}

static int stage(void *owner, Run *r, enum PackKind kind, uint64_t head, uint64_t lease,
                 uint64_t *registration) {
    Image *i = owner;
    pthread_mutex_lock(&lock);
    int rc = EPERM;
    if (!r->stopping && !r->pending && head == r->version && i->plan.kind == kind &&
        (!r->root->place || i == r->root) &&
        (kind == PACK_CANDIDATE ? lease && lease == r->lease : !lease) &&
        (kind == PACK_SERVING ? i == r->root : r->head != NULL) &&
        !memcmp(i->plan.binding, r->root->plan.binding, sizeof i->plan.binding)) {
        uint64_t id = token();
        rc = EIO;
        if (id) {
            i->run = r;
            i->lease = lease;
            *registration = i->registration = id;
            r->pending = i;
            rc = 0;
        }
    }
    pthread_mutex_unlock(&lock);
    return rc;
}

static int publish(void *owner, uint64_t registration, uint64_t head, uint64_t lease) {
    Image *i = owner;
    Run *r = i->run;
    pthread_mutex_lock(&lock);
    int rc = EPERM;
    if (!r->stopping && r->pending == i && i->registration == registration &&
        r->version == head && lease == i->lease && (!lease || lease == r->lease)) {
        Image *old = r->head;
        if (old && old->code.size > pool.limit - pool.retired) rc = ENOSPC;
        else {
            if (old) {
                pool.retired += old->code.size;
                old->charged = true;
            }
            if (hirsel_core_slot_swap(&r->slot, &i->code) != (old ? &old->code : NULL)) abort();
            r->head = i;
            r->pending = NULL;
            r->lease = 0;
            r->version++;
            rc = 0;
        }
    }
    pthread_mutex_unlock(&lock);
    return rc;
}

static void abandon(void *owner, uint64_t registration) {
    Image *i = owner;
    pthread_mutex_lock(&lock);
    if (i->registration != registration || i->run->pending != i) abort();
    i->run->pending = NULL;
    i->registration = 0;
    pthread_mutex_unlock(&lock);
}

static int retire(void *owner, uint64_t registration, bool wait) {
    Image *i = owner;
    Run *r = i->run;
    pthread_mutex_lock(&lock);
    if (i->registration != registration) abort();
    if (i == r->head) {
        if (!wait || hirsel_core_slot_swap(&r->slot, NULL) != &i->code) abort();
        r->head = NULL;
    }
    while (i->code.readers && wait) pthread_cond_wait(&changed, &lock);
    int rc = i->code.readers ? EBUSY : 0;
    if (!rc) {
        if (i->charged) pool.retired -= i->code.size;
        i->registration = 0;
    }
    pthread_mutex_unlock(&lock);
    return rc;
}

static void leave_group(Image *);

void hpr_run_join(Run *r) {
    if (r->started && !r->root->place) pthread_join(r->thread, NULL);
    pthread_mutex_lock(&lock);
    while (r->draining || (r->started && !r->finished)) pthread_cond_wait(&changed, &lock);
    Run **p = &pool.runs;
    while (*p != r) p = &(*p)->next;
    *p = r->next;
    r->root->detached = true;
    if (r->root->group && !r->root->resources && !r->root->handles) leave_group(r->root);
    pthread_mutex_unlock(&lock);

}

int32_t hpr_lease(uint64_t owner, uint64_t previous, uint64_t *id, uint64_t n) {
    if (n != 1) return EINVAL;
    pthread_mutex_lock(&lock);
    Run *r = find(owner);
    int rc = EPERM;
    if (r && r->ready && !r->stopping && r->lease == previous) {
        uint64_t next = previous ? 0 : token();
        rc = EIO;
        if (previous || next) {
            r->lease = *id = next;
            rc = 0;
        }
    }
    pthread_mutex_unlock(&lock);
    return rc;
}

int32_t hpr_checkout(uint64_t owner, uint64_t *ids, uint64_t n) {
    if (n != 2) return EINVAL;
    Pin *p = calloc(1, sizeof *p);
    if (!p) return ENOMEM;
    p->id = token();
    if (!p->id) { free(p); return EIO; }
    pthread_mutex_lock(&lock);
    Run *r = find(owner);
    if (!r || !r->ready || r->stopping || !(p->record = hirsel_core_slot_pin(&r->slot))) {
        pthread_mutex_unlock(&lock);
        free(p);
        return EACCES;
    }
    p->next = r->pins;
    r->pins = p;
    ids[0] = p->id;
    ids[1] = r->version;
    pthread_mutex_unlock(&lock);
    return 0;
}

static int release_escape(Escape *);
static int drop_pin(Pin **link) {
    Pin *p = *link;
    *link = p->next;
    hirsel_core_slot_release(p->record);
    Escape *delivery = p->delivery;
    free(p);
    pthread_cond_broadcast(&changed);
    return delivery ? release_escape(delivery) : 0;
}

int32_t hpr_binding_key(uint64_t owner, uint64_t origin, uint8_t *out, uint64_t n) {
    pthread_mutex_lock(&lock);
    Run *r = find(owner);
    int rc = -EACCES;
    if (r && r->ready && !r->stopping && origin == r->root->registration)
        rc = hpr_place_key(r->root->place, out, n);
    pthread_mutex_unlock(&lock);
    return rc;
}

int32_t hpr_literal(uint64_t owner, uint64_t id, uint64_t origin, uint8_t *out, uint64_t n) {
    pthread_mutex_lock(&lock);
    Run *r = find(owner);
    Pin *p = r ? r->pins : NULL;
    while (p && p->id != id) p = p->next;
    int rc = EACCES;
    if (p && !r->stopping && p->record == &r->root->code && origin == r->root->registration)
        rc = hpr_place_literal(r->root->place, out, n);
    pthread_mutex_unlock(&lock);
    return rc;
}

int32_t hpr_unpin(uint64_t owner, uint64_t id) {
    pthread_mutex_lock(&lock);
    Run *r = find(owner);
    int rc = EACCES;
    if (r) {
        Pin **p = &r->pins;
        while (*p && (*p)->id != id) p = &(*p)->next;
        if (*p) {
            rc = (*p)->busy ? EBUSY : 0;
            if (!rc) rc = drop_pin(p);
        }
    }
    pthread_mutex_unlock(&lock);
    return rc;
}

static int invoke(uint64_t owner, uint64_t id, uint64_t input, int compute, uint64_t *answer, uint64_t n,
                  uint64_t recipient, uint64_t checkout, uint64_t origin, uint64_t ordinal) {
    if (n != 1) return EINVAL;
    pthread_mutex_lock(&lock);
    Run *r = find(owner);
    Pin *p = r ? r->pins : NULL;
    while (p && p->id != id) p = p->next;
    if (!p || p->busy || r->stopping || (ordinal && r->root->registration != origin) || (r->root->place != NULL) != (compute != 0)) {
        pthread_mutex_unlock(&lock);
        return EACCES;
    }
    Request q = {.pin=p, .input=input, .ordinal=ordinal, .granted=compute == 2};
    if (recipient || checkout) {
        Run *dst = find(recipient);
        Pin *receiver = dst ? dst->pins : NULL;
        while (receiver && receiver->id != checkout) receiver = receiver->next;
        if (!receiver || dst == r || dst->stopping || receiver->busy || receiver->delivery ||
            !dst->root->group || !r->root->group) {
            pthread_mutex_unlock(&lock);
            return EACCES;
        }
        dst->incoming++;
        receiver->busy = true;
        q.receiver = receiver;
        q.destination = dst;
    }
    p->busy = true;
    if (r->last) r->last->next = &q;
    else r->first = &q;
    r->last = &q;
    pthread_cond_broadcast(&changed);
    while (!q.done) pthread_cond_wait(&changed, &lock);
    *answer = q.answer;
    pthread_mutex_unlock(&lock);
    return q.error;
}

// A grantless leaf has one root and no nested tasks. Reserve unused funding
// against the real root, so a loan can release only previously withheld bytes.
enum { CEILING = 8 << 20, INITIAL = 4 << 20 };
typedef struct { HirselCoreContext *active; uint64_t withheld; } Funding;
static _Thread_local Funding *funding;

static HirselCoreContext *unit(uint64_t *ceiling) {
    *ceiling = CEILING;
    Funding *f = funding;
    return f ? f->active : NULL;
}

uint64_t *hpr_funding(HirselCoreContext *ctx) {
    return ctx && funding && ctx == funding->active ? &funding->withheld : NULL;
}

static uint8_t dispatch(HirselCoreContext *ctx, const HirselCoreProcessConfig *config,
                        HirselCoreMainResult *result) {
    Run *r = config->state;
    *result = (HirselCoreMainResult){0};
    uint64_t room = 0;
    Funding funds = {.active=ctx};
    funding = &funds;
    if (hpr_give_back_unit_root(CEILING - INITIAL, &room, 1) != 1) {
        funding = NULL;
        return 1;
    }
    funds.active = NULL;
    pthread_mutex_lock(&lock);
    r->ready = true;
    pthread_cond_broadcast(&changed);
    if (r->root->plan.kind == PACK_PREPARE) {
        pthread_mutex_unlock(&lock);
        funds.active = ctx;
        uint64_t code = hirsel_core_slot_call(&r->root->code);
        funds.active = NULL;
        result->kind = code ? 2 : 0;
        result->exit = code > 100 ? 1 : code;
    } else {
        for (;;) {
            while (!r->first && !r->stopping) pthread_cond_wait(&changed, &lock);
            if (!r->first) break;
            Request *q = r->first;
            r->first = q->next;
            if (!r->first) r->last = NULL;
            pthread_mutex_unlock(&lock);
            funds.active = ctx;
            q->answer = hirsel_core_slot_call(q->pin->record);
            funds.active = NULL;
            pthread_mutex_lock(&lock);
            q->pin->busy = false;
            q->done = true;
            pthread_cond_broadcast(&changed);
        }
        while (r->pins) drop_pin(&r->pins);
        pthread_mutex_unlock(&lock);
    }
    funds.active = ctx;
    if (hpr_widen_unit_root(funds.withheld, CEILING, &room, 1) != 1) abort();
    funding = NULL;

    return 0;
}

static void *worker(void *data) {
    Run *r = data;
    HirselCoreProcessConfig config = {.root_limit=CEILING, .state=r};
    uint16_t status = hirsel_core_run(&config, r->entry);
    pthread_mutex_lock(&lock);
    r->finished = r->stopping = true;
    if (r->force) status = 256;
    r->status = status;
    pthread_cond_broadcast(&changed);
    pthread_mutex_unlock(&lock);
    r->ended(r->cell, status);
    return NULL;
}

#include "pool.inc"

void hpr_run_lock(void) { pthread_mutex_lock(&lock); }
void hpr_run_unlock(void) { pthread_mutex_unlock(&lock); }
void hpr_run_wake(void) { pthread_cond_broadcast(&changed); }

uint64_t hpr_run_start(Run *r) {
    if (r->root->place) return admit_place(r);
    r->started = !pthread_create(&r->thread, NULL, worker, r);
    while (r->started && !r->ready && !r->finished) pthread_cond_wait(&changed, &lock);
    return r->ready;
}

extern void hirsel_core_pack_connect(const uintptr_t *);
static void install(void) {
    static const uintptr_t hooks[] = {
        (uintptr_t)hpr_new_run, (uintptr_t)hpr_run_lock, (uintptr_t)hpr_run_unlock,
        (uintptr_t)hpr_run_wake, (uintptr_t)hpr_run_start, (uintptr_t)hpr_run_join, (uintptr_t)hpr_funding
    };
    hirsel_core_pack_connect(hooks);
    static const PackRuntime runtime = {
        .load=load, .release=release, .launch=launch, HIRSEL_PACK_KERNEL_OPS,
        .stage=stage, .publish=publish, .abandon=abandon,
        .retire=retire, .unit=unit,
    };
    installed = hpr_install(&runtime);
}

void hpr_exit_status(uint8_t status) {
    exit_child(status);
}

int32_t hpr_invoke(uint64_t owner, uint64_t id, uint64_t *answer, uint64_t n) {
    return invoke(owner, id, 0, false, answer, n, 0, 0, 0, 0);
}

int32_t hpr_compute(uint64_t owner, uint64_t id, uint64_t input, uint64_t *answer, uint64_t n) {
    return invoke(owner, id, input, true, answer, n, 0, 0, 0, 0);
}

int32_t hpr_finish_place(uint64_t owner, uint64_t origin) {
    pthread_mutex_lock(&lock);
    Run *r = find(owner);
    if (!r || !r->ready || r->stopping || !r->head || !r->head->place ||
        r->head->registration != origin) {
        pthread_mutex_unlock(&lock);
        return EACCES;
    }
    r->draining = true;
    r->stopping = true;
    pthread_cond_broadcast(&changed);
    while (!r->finished) pthread_cond_wait(&changed, &lock);
    int rc = r->status ? EIO : 0;
    r->draining = false;
    pthread_cond_broadcast(&changed);
    pthread_mutex_unlock(&lock);
    return rc;
}

int32_t hpr_granted(uint64_t owner, uint64_t id, uint64_t input, uint64_t *answer, uint64_t n) {
    return invoke(owner, id, input, 2, answer, n, 0, 0, 0, 0);
}

int32_t hpr_compute_from(uint64_t recipient, uint64_t checkout, uint64_t owner, uint64_t pin,
                         uint64_t input, uint64_t *answer, uint64_t n) {
    if (!recipient || !checkout) return EACCES;
    return invoke(owner, pin, input, 1, answer, n, recipient, checkout, 0, 0);
}

int32_t hpr_message(uint64_t owner, uint64_t checkout, uint8_t *out, uint64_t n) {
    pthread_mutex_lock(&lock);
    Run *r = find(owner);
    Pin *p = r ? r->pins : NULL;
    while (p && p->id != checkout) p = p->next;
    int rc = EACCES;
    if (p && !r->stopping && !p->busy && p->delivery && p->delivery->length == n) {
        memcpy(out, p->delivery->bytes, n);
        rc = 0;
    }
    pthread_mutex_unlock(&lock);
    return rc;
}

int32_t hpr_freeze_places(uint64_t owner, uint64_t origin, uint64_t count, uint64_t *mode, uint64_t n) {
    if (n != 1) return EINVAL;
    pthread_mutex_lock(&lock);
    Run *r = find(owner);
    int rc = EACCES;
    if (r && r->ready && !r->stopping && !r->pins && r->root->registration == origin)
        rc = hpr_place_freeze(r->root->place, count, mode);
    pthread_mutex_unlock(&lock);
    return rc;
}

int32_t hpr_compute_frozen(uint64_t owner, uint64_t id, uint64_t origin, uint64_t index,
                           uint64_t input, uint64_t *answer, uint64_t n) {
    if (index >= 50000) return EINVAL;
    return invoke(owner, id, input, true, answer, n, 0, 0, origin, index + 1);
}

extern uint64_t hirsel_core_pack_resident_kib(void);
uint64_t hpr_resident_kib(void) { return hirsel_core_pack_resident_kib(); }
