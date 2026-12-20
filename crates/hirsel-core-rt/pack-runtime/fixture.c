#include "pack_runtime.h"
#include "pack_exec.h"

typedef struct {
    uint64_t id;
    enum PackKind kind;
    int right;
    bool registered, published;
} Pin;

static struct {
    unsigned rights, published, abandoned, retired, opened;
    bool held, revoked;
    uint64_t capacity;
    uintptr_t cell;
    PackEnded ended;
} state;

static uint8_t checked_entry(HirselCoreContext *ctx, const HirselCoreProcessConfig *config,
                             HirselCoreMainResult *result) {
    (void)ctx; (void)config; (void)result;
    return 17;
}

static int load_pin(uint64_t offer, enum PackKind kind, PackImage *out) {
    if (!offer || offer > 100) return EACCES;
    Pin *pin = calloc(1, sizeof(*pin));
    if (!pin) return ENOMEM;
    pin->right = fcntl(2, F_DUPFD_CLOEXEC, 3);
    if (pin->right < 0) { free(pin); return EBADF; }
    ++state.rights;
    pin->id = offer;
    pin->kind = kind;
    *out = (PackImage){pin, 1, 2, offer == 90 ? 5 : 3, 10, checked_entry};
    return 0;
}

static void release_pin(void *owner) {
    Pin *pin = owner;
    if (pin->registered || close(pin->right)) abort();
    free(pin);
    --state.rights;
}

static int launch_pin(void *owner, PackLaunch *launch) {
    launch->inputs = owner;
    return 0;
}

static HirselPackRun *open_grants(const HirselPackPlan *plan, const HirselPackExecution *execution,
                                  HirselPackInputs *input, HirselPackRefusal *refusal) {
    (void)plan; (void)execution; (void)refusal;
    Pin *pin = (Pin *)input;
    if (pin->id == 91) return NULL;
    ++state.opened;
    return (HirselPackRun *)input;
}

static void close_grants(HirselPackRun *run) {
    if (fcntl(((Pin *)run)->right, F_GETFD) < 0) abort();
    --state.opened;
}

static bool admit(const HirselHostPool *pool, HirselPackRun *run, HirselCoreEntry entry,
                  uintptr_t cell, PackEnded ended) {
    (void)pool;
    Pin *pin = (Pin *)run;
    if (pin->id == 92) return false;
    if (pin->kind == PACK_PREPARE) ended(cell, entry(NULL, NULL, NULL));
    else {
        state.cell = cell;
        state.ended = ended;
    }
    return true;
}

static bool request_stop(const HirselPackRun *run, bool force) {
    if (!run || !state.ended) return false;
    if (force) {
        state.ended(state.cell, 256);
        state.ended = NULL;
    }
    return true;
}

static int register_slot(void *owner, HirselPackRun *run, enum PackKind kind, uint64_t head,
                         uint64_t lease, uint64_t *id) {
    Pin *pin = owner;
    if (!run || (kind == PACK_CANDIDATE) != (lease != 0) || head != state.published) return EPERM;
    if (pin->id == 93) return EACCES;
    *id = pin->id + 100;
    pin->registered = true;
    return 0;
}

static int publish(void *owner, uint64_t registration, uint64_t head, uint64_t lease) {
    Pin *pin = owner;
    if (!pin->registered || registration != pin->id + 100 || head != state.published ||
        (lease && (lease != 7 || state.revoked))) return EPERM;
    pin->published = true;
    ++state.published;
    return 0;
}

static void abandon(void *owner, uint64_t registration) {
    Pin *pin = owner;
    if (registration != pin->id + 100 || !pin->registered || pin->published) abort();
    pin->registered = false;
    ++state.abandoned;
}

static int retire(void *owner, uint64_t registration, bool wait) {
    Pin *pin = owner;
    if (!pin->published || !pin->registered || registration != pin->id + 100) abort();
    if (state.held && !wait) return EBUSY;
    pin->registered = false;
    ++state.retired;
    return 0;
}

static HirselCoreContext *unit(uint64_t *ceiling) {
    *ceiling = 100;
    return (HirselCoreContext *)&state.capacity;
}

static HirselCoreResize widen(HirselCoreContext *ctx, uint64_t amount, uint64_t ceiling) {
    uint64_t *capacity = (uint64_t *)ctx;
    if (amount > ceiling - *capacity) return (HirselCoreResize){0, ceiling - *capacity};
    *capacity += amount;
    return (HirselCoreResize){1, 0};
}

static HirselCoreResize shrink(HirselCoreContext *ctx, uint64_t amount) {
    uint64_t *capacity = (uint64_t *)ctx;
    if (amount > *capacity - 60) return (HirselCoreResize){0, *capacity - 60};
    *capacity -= amount;
    return (HirselCoreResize){1, 0};
}

int32_t hpr_fixture(uint32_t command) {
    static const PackRuntime rt = {
        load_pin, release_pin, launch_pin, open_grants, admit, request_stop, close_grants,
        register_slot, publish, abandon, retire, unit, widen, shrink
    };
    switch (command) {
        case 0:
            if (!hpr_install(&rt)) return -1;
            state.capacity = 80;
            state.held = true;
            return 0;
        case 1: state.revoked = true; return 0;
        case 2: state.held = false; return 0;
        case 3: return state.opened + state.rights;
        case 4: return state.published;
        case 5: return state.abandoned;
        case 6: return state.retired;
        case 7: state.revoked = false; return 0;
        default: return -1;
    }
}
