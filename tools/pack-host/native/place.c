#include "pack_runtime.h"
#include "place.h"
#include <sys/mman.h>
#include "platform.h"

extern const unsigned long hpr_imports[], hpr_rows;
typedef uint8_t (*Activate)(HirselCoreContext *, void *, uint64_t);
typedef uint8_t (*Accessor)(HirselCoreContext *, uint64_t *, const void *, uint64_t, uint64_t);
typedef uint8_t (*Drop)(HirselCoreContext *, void *, void *);
typedef uint8_t (*Compute)(HirselCoreContext *, void *, const void *, const void *);

typedef struct HeldOwner {
    struct HeldOwner *next;
    void *handle;
    pid_t creator;
} HeldOwner;

struct Place {
    uintptr_t base, data;
    size_t nt, nd;
    uint64_t plan[PLAN_WORDS], rights[3], entry;
    uint8_t *seed;
    size_t length;
    uint8_t *key;
    size_t key_len;
    void *storage, *table, *capture, *granted;
    bool live, issued, transferred;
    uint64_t frozen_count;
    uint64_t ordinal[2];
    uint64_t (*frozen)[20];
    HirselCoreContext *active;
    HeldOwner *held;
};

static _Thread_local Place *launching;
static _Thread_local Place *worker_place;
static _Thread_local PlaceReply recorded;

void hpr_place_raise_string(HirselCoreContext *ctx, uint64_t site, uint8_t *data,
                            uint64_t length, uint64_t capacity) {
    if (worker_place && ctx == worker_place->active && !capacity && data && !recorded.held)
        recorded = (PlaceReply){.message={data, length, 0}};
    hirsel_core_raise_string(ctx, site, data, length, capacity);
}

PlaceReply hpr_place_recorded(void) {
    PlaceReply result = recorded;
    recorded = (PlaceReply){0};
    return result;
}

extern HeldAdmission hirsel_core_held_new(HirselCoreContext *, const void *, const uint8_t *,
                                          uint64_t, const PlaceLayout *);
extern bool hirsel_core_held_take(void *, const uint8_t *, void *);
extern uint8_t hirsel_core_held_drop(HirselCoreContext *, void *);
extern bool hirsel_core_held_release(HirselCoreContext *, void *, HirselCoreWorklist *, uint64_t);

// Keep the runtime's original witness, payer and resumable drop recipe. The
// worker owns the image through the entire drain, including staged children.
HeldAdmission hpr_place_held_new(HirselCoreContext *ctx, const void *value, const uint8_t *witness,
                                 uint64_t charge, const PlaceLayout *layout) {
    Place *p = worker_place;
    if (!p || ctx != p->active || (layout->clean && (uintptr_t)layout->clean - p->base >= p->nt))
        return (HeldAdmission){0};
    HeldOwner *node = malloc(sizeof *node);
    if (!node) return (HeldAdmission){0};
    HeldAdmission a = hirsel_core_held_new(ctx, value, witness, charge, layout);
    if (a.handle) {
        *node = (HeldOwner){p->held, a.handle, process_id()};
        p->held = node;
    } else free(node);
    return a;
}

static HeldOwner **held_owner(void *handle) {
    if (!worker_place) return NULL;
    HeldOwner **at = &worker_place->held;
    while (*at && (*at)->handle != handle) at = &(*at)->next;
    return *at ? at : NULL;
}

bool hpr_place_child_held(void *handle) {
    HeldOwner **at = held_owner(handle);
    return at && (*at)->creator == process_id();
}

bool hpr_place_reply(HirselCoreContext *ctx, HirselCoreStringMessage message, void *held) {
    if (!worker_place || worker_place->active != ctx || recorded.message.data || recorded.held ||
        message.capacity || (held && !held_owner(held))) return false;
    recorded = (PlaceReply){message, held};
    return true;
}

static void transfer(HeldOwner **at) {
    HeldOwner *node = *at;
    *at = node->next;
    free(node);
}

bool hpr_place_held_take(void *handle, const uint8_t *witness, void *out) {
    HeldOwner **at = held_owner(handle);
    if (handle == recorded.held || !at || !hirsel_core_held_take(handle, witness, out)) return false;
    transfer(at);
    return true;
}

uint8_t hpr_place_held_drop(HirselCoreContext *ctx, void *handle) {
    HeldOwner **at = held_owner(handle);
    if (handle == recorded.held || !at || worker_place->active != ctx) return 1;
    transfer(at);
    return hirsel_core_held_drop(ctx, handle);
}

bool hpr_place_held_release(HirselCoreContext *ctx, void *handle, HirselCoreWorklist *list, uint64_t point) {
    HeldOwner **at = held_owner(handle);
    if (handle == recorded.held || !at || worker_place->active != ctx) return false;
    transfer(at);
    return hirsel_core_held_release(ctx, handle, list, point);
}

HirselCoreHostOutcome hpr_place_host_clock(HirselCoreContext *ctx, uint8_t op, uint64_t grant,
                                          HirselCoreBuffer *operand, uint8_t mode, uint64_t site) {
    (void)operand;
    (void)mode;
    (void)site;
    Place *p = launching;
    struct timespec now;
    if (!p || ctx != p->active || grant != p->rights[0] || (op != 10 && op != 11 && op != 184))
        return (HirselCoreHostOutcome){.error.tag=2};
    clockid_t clock = op == 10 ? CLOCK_REALTIME : op == 11 ? CLOCK_MONOTONIC :
#ifdef __APPLE__
        CLOCK_MONOTONIC;
#else
        CLOCK_BOOTTIME;
#endif
    if (pack_os(clock_gettime, clock, &now)) return (HirselCoreHostOutcome){.error.tag=5};
    uint64_t ns = now.tv_sec * 1000000000ul + now.tv_nsec;
    return (HirselCoreHostOutcome){.value=op == 10 ? ns / 1000000 : ns};
}

uint64_t hpr_place_args_len(const HirselCoreContext *ctx, uint64_t grant) {
    Place *p = launching;
    if (!p || ctx != p->active || grant != p->rights[2]) return UINT64_MAX;
    return 0;
}

uint64_t hpr_place_serving_entry(const HirselCoreContext *ctx, uint64_t role) {
    Place *p = launching;
    if (!p || p->active != ctx || role != 4 || p->issued) return 0;
    p->issued = true;
    return p->entry;
}

HirselCoreHostOutcome hpr_place_seed_read(HirselCoreContext *ctx, uint64_t grant, uint64_t part,
                                     HirselCoreBuffer *output, uint64_t site) {
    (void)site;
    Place *p = launching;
    if (!p || ctx != p->active || !p->issued || grant != p->rights[1] || part || !output)
        return (HirselCoreHostOutcome){.error.tag=2};
    if (p->length) {
        size_t n = p->length;
        HirselCoreAllocation a = hirsel_core_alloc(ctx, NULL, n, 8, (n + 7) & ~7ul, false,
                                                   HIRSEL_CORE_NATIVE_PLAIN);
        if (!a.pointer) return (HirselCoreHostOutcome){.error.tag=1, .value=n, .written=a.capacity.available};
        memcpy(a.pointer, p->seed, n);
        *output = (HirselCoreBuffer){a.pointer, n, n};
    }
    return (HirselCoreHostOutcome){0};
}

uint64_t hpr_place_data(Place *p) { return p->data; }

int hpr_place_reserve(Place **out, Record *r, size_t nt, size_t nd, uint64_t *symbols, size_t n) {
    if (!nt || !nd || nt > (16u<<20) || nd > (16u<<20) || n != hpr_rows) return EINVAL;
    Place *p = calloc(1, sizeof *p);
    if (!p) return ENOMEM;
    int fd = image_file();
    if (fd < 0) { free(p); return errno; }
#ifdef __APPLE__
    size_t mask = getpagesize() - 1;
#else
    size_t mask = 4095;
#endif
    size_t offset = (nt + mask) & ~mask;
    size_t size = offset + nd;
    void *base = (void *)pack_os(mmap, NULL, size, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (base == MAP_FAILED) {
        int error = errno;
        close(fd);
        free(p);
        return error;
    }
    p->nt = nt;
    p->nd = nd;
    p->base = (uintptr_t)base;
    p->data = p->base + offset;
    *r = (Record){.text=p->base, .fd=fd, .size=size};
    *out = p;
    memcpy(symbols, hpr_imports, n * sizeof *symbols);
    return 0;
}

static int put(int fd, const uint8_t *src, size_t len, size_t at) {
    while (len) {
        ssize_t wrote = pack_os(pwrite, fd, src, len, at);
        if (wrote < 0 && errno == EINTR) continue;
        if (wrote <= 0) return wrote ? errno : EIO;
        src += wrote;
        at += wrote;
        len -= wrote;
    }
    return 0;
}

int hpr_place_map(Place **owner, Record *r, const uint8_t *text, size_t nt, const uint8_t *data,
              size_t nd, const uint64_t *plan, const uint8_t *seed, size_t length) {
    Place *p = *owner;
    if (!p || r->entry || p->seed || nt != p->nt || nd != p->nd || length > (1u<<20) ||
        !plan[SCOPE] || !plan[EPOCH] || !plan[ALLOWANCE] || plan[ALLOWANCE] > (4u<<20) ||
        !plan[TABLE_SIZE] || plan[TABLE_SIZE] > plan[ALLOWANCE] || !plan[TABLE_ALIGN] ||
        plan[TABLE_ALIGN] > 4096 || (plan[TABLE_ALIGN] & (plan[TABLE_ALIGN]-1)) ||
        plan[DESCRIPTOR] < hpr_rows * 8 || plan[DESCRIPTOR] >= nd ||
        plan[NAME] < hpr_rows * 8 || plan[NAME] >= nd || !plan[NAME_LEN] ||
        plan[NAME_LEN] > nd - plan[NAME]) return EINVAL;
    for (size_t j = ACTIVATE; j <= ADAPTER; j++) {
        if (plan[j] >= nt) return EINVAL;
        for (size_t k = ACTIVATE; k < j; k++) if (plan[k] == plan[j]) return EINVAL;
    }
    if (plan[GRANTED] && (plan[GRANTED] >= nt || plan[GRANT_DESCRIPTOR] < hpr_rows * 8 ||
        plan[GRANT_DESCRIPTOR] >= nd || plan[GRANTED] == plan[ADAPTER])) return EINVAL;
    if (plan[HANDOFF] && (plan[HANDOFF] < hpr_rows * 8 || plan[HANDOFF] > nd - 8 ||
                          (plan[HANDOFF] & 7))) return EINVAL;
    memcpy(p->plan, plan, sizeof p->plan);
    if (length) {
        p->seed = malloc(length);
        if (!p->seed) return ENOMEM;
        memcpy(p->seed, seed, length);
        p->length = length;
    }
    int fd = r->fd;
    if (pack_os(ftruncate, fd, r->size)) return errno;
    int error = put(fd, text, nt, 0);
    if (!error) error = put(fd, data, nd, p->data - p->base);
    if (error) return error;
#ifdef __APPLE__
    if (pack_os(mprotect, (void *)p->base, r->size, PROT_READ | PROT_WRITE)) return errno;
    memcpy((void *)p->base, text, nt);
    memcpy((void *)p->data, data, nd);
    if (pack_os(mprotect, (void *)p->base, r->size, PROT_READ)) return errno;
    sys_icache_invalidate((void *)p->base, nt);
#else
    if (fcntl(fd, F_ADD_SEALS, F_SEAL_WRITE | F_SEAL_GROW | F_SEAL_SHRINK | F_SEAL_SEAL)) return errno;
    // Replace exactly the reservation used for checked relative relocations.
    if ((void *)pack_os(mmap, (void *)p->base, r->size, PROT_READ, MAP_SHARED | MAP_FIXED, fd, 0) == MAP_FAILED)
        return errno;
#endif
    if (memcmp((void *)p->base, text, nt) || memcmp((void *)p->data, data, nd)) return EBADMSG;
    if (pack_os(mprotect, (void *)p->base, nt, PROT_READ | PROT_EXEC)) return errno;
    r->entry = p->base + plan[ACTIVATE];
    return 0;
}

void hpr_place_free(Place *p) {
    if (!p) return;
    if (p->live || p->held) abort();
    if (p->frozen && pack_os(munmap, p->frozen, p->frozen_count * sizeof *p->frozen)) abort();
    free(p->storage);
    free(p->key);
    free(p->seed);
    free(p);
}

int hpr_place_key(Place *p, uint8_t *out, size_t n) {
    if (!p || (n && n != p->key_len)) return -EINVAL;
    if (n) memcpy(out, p->key, n);
    return p->key_len;
}

int hpr_place_literal(Place *p, uint8_t *output, size_t n) {
    if (!p || n != p->plan[NAME_LEN]) return EINVAL;
    memcpy(output, (void *)(p->data + p->plan[NAME]), n);
    return 0;
}

int hpr_place_finish(Place *p, HirselCoreContext *ctx) {
    worker_place = p;
    int error = 0;
    if (p->live) {
        p->live = false;
        uint8_t unit;
        Drop drop = (Drop)(p->base + p->plan[DROP]);
        if (drop(ctx, &unit, p->table)) error = EIO;
    }
    while (p->held) {
        void *handle = p->held->handle;
        if (hpr_place_held_drop(ctx, handle)) error = EIO;
    }
    worker_place = NULL;
    p->active = NULL;
    return error;
}

typedef uint8_t (*Transfer)(HirselCoreContext *, void *, void *, uint64_t);

static uint8_t no_entry(HirselCoreContext *ctx) {
    hirsel_core_raise_string(ctx, 0, (uint8_t *)"NoEntry", 7, 0);
    return 1;
}

uint8_t hpr_place_installed_bindings(HirselCoreContext *ctx, void *out, uint64_t entry,
                                     uintptr_t descriptor, uint64_t a, uint64_t b, uint64_t c, uint64_t d) {
    Place *p = launching;
    uint64_t hash[] = {a,b,c,d};
    if (!p || !out || p->active != ctx || !p->live || !p->issued || p->transferred ||
        entry != p->entry || !p->plan[HANDOFF] || descriptor != p->data + p->plan[HANDOFF] ||
        memcmp(hash, p->plan + OUTPUT, sizeof hash)) return no_entry(ctx);
    uintptr_t target = descriptor + *(const uint64_t *)descriptor;
    if (target - p->base >= p->nt) return no_entry(ctx);
    p->transferred = true;
    return ((Transfer)target)(ctx, out, p->table, p->entry);
}

int hpr_place_start(Place *p, HirselCoreContext *ctx, const HirselCoreProcessConfig *config) {
    uint64_t *v = p->plan;
    size_t align = v[TABLE_ALIGN] < 8 ? 8 : v[TABLE_ALIGN];
    p->storage = malloc(v[TABLE_SIZE] + align - 1);
    if (!p->storage) return ENOMEM;
    p->table = (void *)(((uintptr_t)p->storage + align - 1) & ~(align - 1));
    worker_place = p;
    p->active = ctx;
    Activate activate = (Activate)(p->base + v[ACTIVATE]);
    if (activate(ctx, p->table, v[ALLOWANCE])) return EIO;
    p->live = true;
    Accessor fact = (Accessor)(p->base + v[FACT]);
    Accessor key = (Accessor)(p->base + v[KEY]);
    size_t count = v[GRANTED] ? 2 : 1;
    for (size_t index = 0; index < count; index++) {
        uint64_t row[10] = {0};
        for (size_t j = 0; j < 10; j++) {
            if (fact(ctx, &row[j], p->table, index, j)) return EIO;
            if ((j == 0 && row[j]) || (j == 1 && row[j] != count)) return EACCES;
        }
        if (row[2] >= count || row[3] != p->data + v[row[2] ? GRANT_DESCRIPTOR : DESCRIPTOR] ||
            !row[4] || (row[4] & 7) || !row[5] || row[5] > v[ALLOWANCE] || !row[6] ||
            !row[7] || row[7] > v[ALLOWANCE] - p->key_len || row[8] || row[9]) return EACCES;
        void **capture = row[2] ? &p->granted : &p->capture;
        if (*capture) return EACCES;
        *capture = (void *)row[4];
        p->ordinal[row[2]] = index;
        size_t prior = p->key_len;
        p->key_len += row[7];
        uint8_t *keys = realloc(p->key, p->key_len);
        if (!keys) return ENOMEM;
        p->key = keys;
        for (size_t at = 0; at < row[7]; at += 8) {
            uint64_t word;
            if (key(ctx, &word, p->table, index, at)) return EIO;
            size_t left = row[7] - at;
            memcpy(p->key + prior + at, &word, left < 8 ? left : 8);
        }
        if (index && (prior <= 17 || row[7] <= 17 ||
            memcmp(p->key + prior - 17, p->key + p->key_len - 17, 17))) return EACCES;
    }
    uint64_t tokens[4];
    if (random_bytes(tokens, sizeof tokens)) return EIO;
    for (size_t j = 0; j < 4; j++) if (!tokens[j]) return EIO;
    memcpy(p->rights, tokens, sizeof p->rights);
    p->entry = tokens[3];
    HirselCoreProcessConfig startup = *config;
    startup.grants = p->rights;
    startup.grants_len = 3;
    HirselCoreMainResult result = {0};
    HirselCoreEntry factory = (HirselCoreEntry)(p->base + v[FACTORY]);
    launching = p;
    uint8_t failed = factory(ctx, &startup, &result);
    launching = NULL;
    return failed || !p->issued || result.kind || (v[HANDOFF] && !p->transferred) ? EACCES : 0;
}

// Only the checked plain BoundCompute[u64,u64] reaches this path. Its
// immutable descriptor pointers stay pinned by the owning image.
int hpr_place_freeze(Place *p, uint64_t count, uint64_t *mode) {
    if (!p || !p->live || !p->capture || p->plan[TABLE_SIZE] != 1384 || count > 50000) return EINVAL;
    if (!count) {
        if (!p->frozen) return ENOENT;
        if (pack_os(munmap, p->frozen, p->frozen_count * sizeof *p->frozen)) return errno;
        p->frozen = NULL;
    } else {
        if (p->frozen) return EBUSY;
        size_t bytes = count * sizeof *p->frozen;
        void *storage = (void *)pack_os(mmap, NULL, bytes, PROT_READ | PROT_WRITE, MAP_ANONYMOUS | MAP_PRIVATE, -1, 0);
        if (storage == MAP_FAILED) return errno;
        p->frozen = storage;
        for (size_t j = 0; j < count; ++j) memcpy(p->frozen[j], p->capture, sizeof *p->frozen);
    }
    p->frozen_count = count;
    *mode = p->transferred;
    return 0;
}

int hpr_place_call(Place *p, HirselCoreContext *ctx, bool granted, uint64_t input,
                   uint64_t *answer, uint64_t ordinal) {
    recorded = (PlaceReply){0};
    worker_place = p;
    if (granted && !p->granted) return EACCES;
    Compute compute = (Compute)(p->base + p->plan[granted ? GRANTED : ADAPTER]);
    HirselCoreBuffer arg = {(uint8_t *)&input, 8, 0};
    // The pinned Runner Outcome uses the Refusal niche for Returned.
    enum { RETURNED = 11 };
    struct { uint8_t tag; HirselCoreBuffer bytes; uint64_t room[12]; } result = {0};
    struct { uint64_t direct[27], caller[4]; HirselCoreBuffer argument; } job = {.argument=arg};
    // JobGrant[()] uses the first spare capacity of FromAttempt for Direct.
    job.direct[2] = UINT64_C(0x8000000000000001);
    if (ordinal > p->frozen_count) return EACCES;
    void *capture = ordinal ? p->frozen[ordinal - 1] : granted ? p->granted : p->capture;
    if (compute(ctx, &result, capture,
                granted ? (void *)&job : (void *)&arg)) return EIO;
    if (result.tag != RETURNED) return EIO;
    int rc = result.bytes.len == 8 && result.bytes.data ? 0 : EPROTO;
    if (!rc) memcpy(answer, result.bytes.data, sizeof *answer);
    if (result.bytes.capacity)
        hirsel_core_free_value(ctx, result.bytes.data, (result.bytes.capacity + 7) & ~7ul);
    return rc;
}

uint64_t hpr_place_allowance(Place *p) { return p->plan[ALLOWANCE]; }

bool hpr_place_view(Place *p, const uint8_t **bytes, size_t *length) {
    if (!*bytes) {
        *bytes = (const uint8_t *)(p->data + p->plan[NAME]);
        *length = p->plan[NAME_LEN];
    }
    uintptr_t offset = (uintptr_t)*bytes - p->data;
    return offset >= hpr_rows * 8 && offset < p->nd && *length && *length <= p->nd - offset;
}

bool hpr_place_detach(Place *p, void *handle) {
    HeldOwner **at = &p->held;
    while (*at && (*at)->handle != handle) at = &(*at)->next;
    if (!*at) return false;
    transfer(at);
    return true;
}

int hpr_place_finalize(Place *p, HirselCoreContext *ctx, void *handle) {
    worker_place = p;
    p->active = ctx;
    int error = hirsel_core_held_drop(ctx, handle) ? EIO : 0;
    worker_place = NULL;
    if (!p->live) p->active = NULL;
    return error;
}

void hpr_place_socket_drop(HirselCoreContext *ctx, uint64_t socket) {
    (void)ctx;
    (void)socket;
}

HirselCoreHostOutcome hpr_place_place_link_close(HirselCoreContext *ctx, uint64_t link,
                                                 uint64_t mask, uint64_t site) {
    (void)ctx;
    (void)link;
    (void)mask;
    (void)site;
    return (HirselCoreHostOutcome){.error.tag=2};
}

void hpr_place_prepare_fields(const HirselCoreContext *ctx, HirselCoreBuffer *out) {
    (void)ctx;
    *out = (HirselCoreBuffer){0};
}

static uint8_t run_binding(HirselCoreContext *ctx, void *out, uint64_t handle, uint64_t row,
                           const void *input, bool granted) {
    Place *p = launching;
    if (!p || p->active != ctx || !p->transferred || handle != p->entry ||
        row != p->ordinal[granted] || (granted && !p->granted)) return no_entry(ctx);
    Compute compute = (Compute)(p->base + p->plan[granted ? GRANTED : ADAPTER]);
    return compute(ctx, out, granted ? p->granted : p->capture, input);
}

uint8_t hpr_place_runner_compute(HirselCoreContext *ctx, void *out, uint64_t handle,
                                 uint64_t row, const void *input) {
    return run_binding(ctx, out, handle, row, input, false);
}

uint8_t hpr_place_runner_granted(HirselCoreContext *ctx, void *out, uint64_t handle,
                                 uint64_t row, void *job) {
    return run_binding(ctx, out, handle, row, job, true);
}

// The generic Runner handoff constructs closures for all row kinds. A
// compute-only plan cannot grant a write, query or filesystem capability.
uint8_t hpr_place_unregistered(HirselCoreContext *ctx, void *out, uint64_t handle,
                               uint64_t row, const void *a, const void *b) {
    (void)out; (void)handle; (void)row; (void)a; (void)b;
    return no_entry(ctx);
}

uint8_t hpr_place_no_write(HirselCoreContext *ctx, void *out, uint64_t handle,
                           uint64_t row, const void *a, const void *b, const void *c) {
    (void)c;
    return hpr_place_unregistered(ctx, out, handle, row, a, b);
}

HirselCoreHostOutcome hpr_place_host_op(HirselCoreContext *ctx, uint8_t op, uint64_t handle,
                                        HirselCoreBuffer *buf, uint8_t mode, uint64_t site) {
    (void)ctx; (void)op; (void)handle; (void)buf; (void)mode; (void)site;
    return (HirselCoreHostOutcome){.error.tag=2};
}

HirselCoreStatOutcome hpr_place_host_stat(HirselCoreContext *ctx, uint8_t op, uint64_t handle,
                                          HirselCoreBuffer *buf, uint8_t mode, uint64_t site) {
    return (HirselCoreStatOutcome){hpr_place_host_op(ctx, op, handle, buf, mode, site), 0};
}

HirselCoreHostOutcome hpr_place_host_at(HirselCoreContext *ctx, uint8_t op, uint64_t handle,
                                        uint64_t offset, HirselCoreBuffer *buf, uint64_t site) {
    (void)offset;
    return hpr_place_host_op(ctx, op, handle, buf, 0, site);
}

void hpr_place_hostfile_drop(HirselCoreContext *ctx, uint64_t handle) {
    (void)ctx; (void)handle;
}
