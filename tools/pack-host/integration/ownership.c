#define _GNU_SOURCE
#include "native.h"
#include "pack_exec.h"
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <unistd.h>

extern const unsigned long hpr_rows;
typedef struct {
    size_t bytes, align;
    uint64_t logical;
    HirselCoreDropRecipe clean;
} PlaceLayout;
typedef struct { void *handle; uint64_t available; } HeldAdmission;
extern HeldAdmission hpr_place_held_new(HirselCoreContext *, const void *, const uint8_t *, uint64_t,
                                        const PlaceLayout *);
extern bool hpr_place_held_take(void *, const uint8_t *, void *);
extern uint8_t hpr_place_held_drop(HirselCoreContext *, void *);
extern bool hpr_place_reply(HirselCoreContext *, uint8_t *, uint64_t, uint64_t, void *);
extern int hpr_transfer_held(uint64_t, uint64_t, uint64_t, uint64_t, void *, uint64_t *);
extern int hpr_escape_message(uint64_t, uint64_t, uint64_t, uint64_t, uint8_t *, uint64_t, uint64_t,
                              uint64_t *);
enum {
    SCOPE, EPOCH, MOUNTS, ALLOWANCE, ACTIVATE, FACT, KEY, DROP, ADOPT, FACTORY,
    COMPUTE, GRANTED, TABLE_SIZE, TABLE_ALIGN, NAME, NAME_LEN, HANDOFF, OUTPUT, IDENTITY = 21, PLAN_WORDS = 25
};
typedef struct { uint64_t handle, status; } Adopted;
extern Adopted hpr_place_adopt_bindings(HirselCoreContext *, void *, const uint64_t *);
extern void hpr_place_release_bindings(HirselCoreContext *, uint64_t);
extern uint8_t hpr_place_installed_bindings(HirselCoreContext *, void *, uint64_t, uint64_t, uint64_t,
                                            uint64_t, uint64_t, uint64_t);
typedef struct { uint64_t out, row, a, b, dispatcher, identity[4]; } Request;
typedef uint8_t RowCall(HirselCoreContext *, uint64_t, const Request *);
extern RowCall hpr_place_runner_compute, hpr_place_runner_granted, hpr_place_unregistered, hpr_place_no_write;
extern uint64_t hirsel_core_pool_pin_pc(uintptr_t, uint8_t *, uint64_t *);
extern void hirsel_core_pool_unpin(uint64_t);
extern void *hirsel_core_code_bind(void *);
extern void *hirsel_core_code_share(void *);
extern void hirsel_core_code_identity(void *, HirselCoreBuffer *);
extern void hirsel_core_code_drop(void *);
extern void hpr_place_raise_string(HirselCoreContext *, uint64_t, uint8_t *, uint64_t, uint64_t);
static bool transfer_reply, distinct_pools;
static uint64_t *child_drops;
extern uint64_t hpr_place_serving_entry(const HirselCoreContext *, uint64_t);
extern HirselCoreHostOutcome hpr_place_seed_read(HirselCoreContext *, uint64_t, uint64_t,
                                                HirselCoreBuffer *, uint64_t);

typedef struct {
    uint64_t owner, origin, pin, text, data, grant, handle;
    void *slot;
    void *held[2];
    int fd;
    unsigned order, swept;
} Generation;

static Generation old, next;
static unsigned released;
static unsigned cleaned;
static enum { STARTS, NOT_ADOPTED, FAILS_ADOPTED, RELEASED, TAKEN } replacement;
static const uint8_t witness[32] = {23};
static _Thread_local Generation *current;

static uint8_t activate(HirselCoreContext *ctx, void *table, uint64_t allowance) {
    assert(ctx && (allowance == 1024 || allowance == 2048));
    current = allowance == 1024 ? &old : &next;
    *(Generation **)table = current;
    return 0;
}

static uint8_t fact(HirselCoreContext *ctx, uint64_t *out, Generation **table,
                    uint64_t row, uint64_t field) {
    assert(ctx && *table == current && !row);
    const uint64_t facts[] = {0, 1, 0, 0, 0, 128, 128, 9, 0, 0};
    assert(field < sizeof facts / sizeof *facts && field != 3 && field != 4 && field != 8);
    *out = facts[field];
    return 0;
}

static uint8_t key(HirselCoreContext *ctx, uint64_t *out, Generation **table,
                   uint64_t row, uint64_t at) {
    assert(ctx && *table == current && !row && (at == 0 || at == 8));
    *out = at ? '9' : UINT64_C(0x3837363534333231);
    return 0;
}

static uint8_t adopt(HirselCoreContext *ctx, uint64_t *out, Generation **table) {
    assert(ctx && *table == current && !current->swept);
    const bool large = replacement == NOT_ADOPTED && current == &next;
    const uint64_t shape[] = {current->text, 0, 0, 0, large ? 4096 : 8, 8, current->text + 128};
    Adopted got = hpr_place_adopt_bindings(ctx, table, shape);
    if (large) {
        assert(!got.handle && got.status == 1 && current->swept == 1);
        return got.status;
    }
    assert(got.handle && !got.status);
    // A Place adopts one table. The refused one is released by the host.
    Generation *spare = current;
    assert(hpr_place_adopt_bindings(ctx, &spare, shape).status && current->swept == 1);
    current->swept = 0;
    *out = current->handle = got.handle;
    return 0;
}

static bool sweep(HirselCoreContext *ctx, void *rows, uint64_t *cursor, HirselCoreWorklist *list) {
    Generation *g = *(Generation **)rows;
    assert(ctx && list && !*cursor && !g->order && !g->swept);
    g->swept = 1;
    return true;
}

// A call names its Place's table, that table's type and a descriptor in its own data.
static void row_calls(HirselCoreContext *ctx, bool adopted) {
    uint64_t input = 40;
    HirselCoreBuffer arg = {(void *)&input, 8, 0};
    struct { uint8_t tag; HirselCoreBuffer bytes; } answer = {0};
    const uint64_t at = current->data + hpr_rows * 8, handle = current->handle;
    const Request good = {(uintptr_t)&answer, 0, (uintptr_t)&arg, 0, at + 32, {current->text}};
    RowCall *const runs[] = {hpr_place_runner_compute, hpr_place_runner_granted};
    for (int i = 0; i < 2; i++) {
        answer.tag = 0;
        assert(runs[i](ctx, handle, &good) == !adopted && answer.tag == (adopted ? 11 : 0));
        assert(!adopted || *(uint64_t *)answer.bytes.data == 42);
        answer.tag = 0;
        assert(runs[i](ctx, 0, &good) && runs[i](ctx, handle + 1, &good));
        for (int word = 0; word < 4; word++) {
            Request other = good;
            other.identity[word] ^= 1;
            assert(runs[i](ctx, handle, &other));
        }
        // Outside the data on either side, then a descriptor whose code is outside the text.
        const uint64_t descriptors[] = {current->data - 8, current->data + 8192, at + 16};
        for (int d = 0; d < 3; d++) {
            Request other = good;
            other.dispatcher = descriptors[d];
            assert(runs[i](ctx, handle, &other));
        }
        assert(!answer.tag);
    }
    // This host runs no write and no query.
    assert(hpr_place_unregistered(ctx, handle, &good) && hpr_place_no_write(ctx, handle, &good) && !answer.tag);
}

// The factory's own copy of the table, which it releases when it fails.
static uint8_t take(HirselCoreContext *ctx, Generation **out, Generation **table) {
    assert(ctx && *table == current);
    *out = *table;
    return 0;
}

static void taken_table(HirselCoreContext *ctx, uint64_t entry) {
    const uint64_t at = current->data + hpr_rows * 8 + 128;
    Generation *table = NULL;
    assert(hpr_place_installed_bindings(ctx, &table, entry + 1, at, 5, 6, 7, 8));
    assert(hpr_place_installed_bindings(ctx, &table, entry, at - 96, 5, 6, 7, 8));
    assert(hpr_place_installed_bindings(ctx, &table, entry, at, 5, 6, 7, 9) && !table);
    assert(!hpr_place_installed_bindings(ctx, &table, entry, at, 5, 6, 7, 8) && table == current);
    assert(hpr_place_installed_bindings(ctx, &table, entry, at, 5, 6, 7, 8));
    assert(!table->swept);
    table->swept = 1;
}

static uint8_t factory(HirselCoreContext *ctx, const HirselCoreProcessConfig *config,
                       HirselCoreMainResult *result) {
    assert(config->grants_len == 3 && !result->kind);
    assert(!hpr_place_serving_entry(ctx, 5));
    const uint64_t entry = hpr_place_serving_entry(ctx, 4);
    assert(entry && !hpr_place_serving_entry(ctx, 4));
    if (replacement && current == &next) {
        assert(replacement != NOT_ADOPTED);
        if (replacement == TAKEN) taken_table(ctx, entry);
        if (replacement == RELEASED) {
            hpr_place_release_bindings(ctx, current->handle + 1);
            assert(!current->swept);
            hpr_place_release_bindings(ctx, current->handle);
            assert(current->swept == 1);
            row_calls(ctx, false);
        }
        return 1;
    }
    if (current == &next) row_calls(ctx, true);
    current->grant = config->grants[1];
    PlaceLayout layout = {sizeof(uint64_t), 8, 8, (HirselCoreDropRecipe)(current->text + 96)};
    for (uint64_t i = 0; i < 2; i++) {
        current->held[i] = hpr_place_held_new(ctx, &i, witness, 256, &layout).handle;
        assert(current->held[i]);
    }
    uint64_t out = 42;
    uint8_t wrong[32] = {23};
    wrong[31] = 1;
    assert(!hpr_place_held_take(current->held[0], wrong, &out) && out == 42);
    if (current == &next) {
        HirselCoreBuffer output = {0};
        assert(hpr_place_seed_read(ctx, old.grant, 0, &output, 0).error.tag == 2);
        assert(!output.data);
        assert(!hpr_place_held_take(old.held[0], witness, &out) && out == 42);
        assert(hpr_place_held_drop(ctx, old.held[1]) && !cleaned);
        layout.clean = (HirselCoreDropRecipe)(old.text + 96);
        assert(!hpr_place_held_new(ctx, &out, witness, 256, &layout).handle);
    }
    return 0;
}

static bool clean(HirselCoreContext *ctx, void *value, uint64_t *cursor, HirselCoreWorklist *list) {
    assert(ctx && list && !*cursor);
    if (*(uint64_t *)value == 919) {
        assert(child_drops && !*child_drops);
        *child_drops = getpid();
        return true;
    }
    current = cleaned < 2 ? &old : &next;
    assert(current->order == 1 + cleaned / 2);
    assert(*(uint64_t *)value == 1 - cleaned % 2);
    assert(fcntl(current->fd, F_GET_SEALS) == 15);
    assert(*(uint8_t *)(current->data + hpr_rows * 8 + 8) == (current == &old ? 'a' : 'b'));
    cleaned++;
    return true;
}

static uint8_t drop(HirselCoreContext *ctx, void *unit, Generation **table) {
    current = *table;
    assert(ctx && unit && *table == current && !current->order && current->swept == 1);
    assert(fcntl(current->fd, F_GET_SEALS) == 15);
#ifdef __aarch64__
    assert(*(uint32_t *)current->text == 0x58000050);
#else
    assert(*(uint8_t *)current->text == 0x48);
#endif
    assert(*(uint8_t *)(current->data + hpr_rows * 8 + 8) == (current == &old ? 'a' : 'b'));
    current->order = ++released;
    return 0;
}

static uint8_t compute(HirselCoreContext *ctx, void *raw, Generation **table, uint64_t row,
                       HirselCoreBuffer *input) {
    assert(ctx && !row && input->len == 8 && !(*table)->swept);
    struct Result { uint8_t tag; HirselCoreBuffer bytes; };
    static uint64_t answer;
    memcpy(&answer, input->data, 8);
    if (answer == 99) for (;;) {}
    if (transfer_reply && *table == &old) {
        HirselCoreStringMessage msg = {(void *)(old.data+hpr_rows*8+8), 1, 0};
        if (answer == 38) {
            hpr_place_raise_string(ctx, 99, (void *)msg.data, msg.len, 0);
            return 1;
        }
        assert(!hpr_place_reply(ctx, msg.data, msg.len, msg.capacity, next.held[0]));
        if (answer == 39) msg.data = (void *)(next.data+hpr_rows*8+8);
        if (answer == 37) {
            uint64_t value = 919;
            PlaceLayout layout = {8, 8, 8, (HirselCoreDropRecipe)(old.text + 96)};
            void *held = hpr_place_held_new(ctx, &value, witness, 256, &layout).handle;
            assert(held && hpr_place_reply(ctx, msg.data, msg.len, msg.capacity, held));
            assert(hpr_place_held_drop(ctx, held));
        } else assert(hpr_place_reply(ctx, msg.data, msg.len, msg.capacity, old.held[0]));
    }
    answer += *table == &old ? 1 : 2;
    *(struct Result *)raw = (struct Result){11, {(void *)&answer, 8, 0}};
    return 0;
}

static void jump(uint8_t *where, uintptr_t target) {
#ifdef __aarch64__
    uint32_t jump[] = {0x58000050, 0xd61f0200};
    memcpy(where, jump, sizeof jump);
    memcpy(where + 8, &target, sizeof target);
#else
    where[0] = 0x48;
    where[1] = 0xb8;
    memcpy(where + 2, &target, sizeof target);
    where[10] = 0xff;
    where[11] = 0xe0;
#endif
}

static void start(Generation *g, uint64_t epoch) {
    uint8_t text[176] = {0}, data[8192] = {0}, binding[64] = {0};
    uint64_t layout[3], symbols[hpr_rows], pin[2];
    jump(text, (uintptr_t)activate);
    jump(text+16, (uintptr_t)fact);
    jump(text+32, (uintptr_t)factory);
    jump(text+48, (uintptr_t)drop);
    jump(text+64, (uintptr_t)key);
    jump(text+80, (uintptr_t)compute);
    jump(text+96, (uintptr_t)clean);
    jump(text+112, (uintptr_t)adopt);
    jump(text+128, (uintptr_t)sweep);
    jump(text+144, (uintptr_t)abort);
    jump(text+160, (uintptr_t)take);
    size_t off = hpr_rows * 8;
    assert(off + 136 < sizeof data);
    data[off+8] = g == &old ? 'a' : 'b';
    assert(!hpr_reserve_place(sizeof text, sizeof data, layout, 3, symbols, hpr_rows));
    g->owner = layout[0];
    g->text = layout[1];
    g->data = layout[2];
    binding[32] = epoch;
    uint64_t descriptor[] = {g->text + 80 - (g->data + off + 32), 2, 32};
    memcpy(data + off + 32, descriptor, sizeof descriptor);
    data[off+56] = 3;
    data[off+57] = 'x';
    const uint64_t taking = g->text + 160 - (g->data + off + 128);
    memcpy(data + off + 128, &taking, sizeof taking);
    uint64_t scope = distinct_pools ? epoch : 1;
    uint64_t plan[PLAN_WORDS] = {[SCOPE]=scope, [EPOCH]=epoch, [ALLOWANCE]=epoch*1024,
        [ACTIVATE]=0, [FACT]=16, [FACTORY]=32, [DROP]=48, [KEY]=64, [ADOPT]=112,
        [COMPUTE]=80, [GRANTED]=144, [IDENTITY]=g->text, [TABLE_SIZE]=8, [TABLE_ALIGN]=8,
        [NAME]=off+8, [NAME_LEN]=1};
    if (replacement == TAKEN && g == &next) {
        const uint64_t hash[] = {5, 6, 7, 8};
        plan[HANDOFF] = off + 128;
        memcpy(plan + OUTPUT, hash, sizeof hash);
    }
    assert(!hpr_offer_place(g->owner, text, sizeof text, data, sizeof data, binding, sizeof binding,
                            plan, PLAN_WORDS, data, 1));
    struct stat candidate;
    FILE *maps = fopen("/proc/self/maps", "r");
    assert(maps);
    char line[512];
    unsigned long start, end, node = 0;
    while (fgets(line, sizeof line, maps))
        if (sscanf(line, "%lx-%lx %*s %*s %*s %lu", &start, &end, &node) == 3 && start == g->text) break;
    assert(start == g->text && end == g->data && strstr(line, "r-xs"));
    fclose(maps);
    for (g->fd = 3; g->fd < 1024; g->fd++)
        if (!fstat(g->fd, &candidate) && candidate.st_ino == node) break;
    assert(g->fd < 1024 && fcntl(g->fd, F_GET_SEALS) == 15);
    assert(mprotect((void *)g->data, 1, PROT_READ | PROT_WRITE) == -1 && errno == EACCES);
    int error;
    g->slot = hpr_open(g->owner, 0, scope, epoch, 0, 65536, &error, 1);
    assert(g->slot);
    g->origin = hpr_registration(g->slot);
    assert(!hpr_publish(g->slot, 0, g->origin, 0));
    if (replacement && g == &next) {
        assert(hpr_admit_entry(g->slot) == EACCES);
        hpr_retire(g->slot);
        return;
    }
    assert(!hpr_admit_entry(g->slot));
    assert(!hpr_checkout(g->owner, pin, 2));
    uint8_t entry[9];
    assert(hpr_binding_key(g->owner, g->origin, entry, sizeof entry) == 9);
    assert(!memcmp(entry, "123456789", 9));
    g->pin = pin[0];
}

static void retire(Generation *g, unsigned order) {
    assert(!hpr_finish_place(g->owner, g->origin) && g->order == order);
    assert(cleaned == order * 2);
    uint8_t out;
    assert(hpr_literal(g->owner, g->pin, g->origin, &out, 1) == EACCES);
    hpr_retire(g->slot);
    assert(g->order == order && fcntl(g->fd, F_GETFD) == -1 && errno == EBADF);
    assert(mincore((void *)g->text, 1, &out) == -1 && errno == ENOMEM);
    assert(mincore((void *)g->data, 1, &out) == -1 && errno == ENOMEM);
}

static void backing(Generation *g, bool present) {
    FILE *maps = fopen("/proc/self/maps", "r");
    assert(maps);
    char line[512], link[128], target[128];
    unsigned long addr;
    int text = 0, data = 0;
    while (fgets(line, sizeof line, maps)) {
        if (!strstr(line, "memfd:hmod") || sscanf(line, "%lx-", &addr) != 1) continue;
        if (addr == g->text && strstr(line, "r-xs")) text++;
        if (addr == g->data && strstr(line, "r--s")) data++;
    }
    fclose(maps);
    assert(text == present && data == present);
    snprintf(link, sizeof link, "/proc/self/fd/%d", g->fd);
    ssize_t n = readlink(link, target, sizeof target - 1);
    if (!present) assert(n < 0 && errno == ENOENT);
    else {
        assert(n > 0);
        target[n] = 0;
        assert(strstr(target, "memfd:hmod"));
    }
}

static void automatic(bool shutdown) {
    released = cleaned = 0;
    old = next = (Generation){0};
    transfer_reply = true;
    start(&old, 1);
    start(&next, 2);
    uint64_t answer, offset;
    uint8_t digest[32], out;
    uint64_t band = hirsel_core_pool_pin_pc(old.text+96, digest, &offset);
    assert(band && offset == 96 && digest[0] == 1);
    hirsel_core_pool_unpin(band);
    assert(hpr_compute_from(next.owner, old.pin, old.owner, old.pin, 40, &answer, 1) == EACCES);
    assert(hpr_compute_from(next.owner, next.pin, old.owner, old.pin, 39, &answer, 1) == EACCES);
    assert(!hpr_compute_from(next.owner, next.pin, old.owner, old.pin, 40, &answer, 1) && answer == 41);
    uint64_t cause[2];
    assert(!hpr_checkout(next.owner, cause, 2));
    assert(hpr_compute_from(next.owner, cause[0], old.owner, old.pin, 38, &answer, 1) == EIO);
    assert(!hpr_finish_place(old.owner, old.origin));
    hpr_retire(old.slot);
    assert(cleaned == 1 && released == 1);
    backing(&old, true);
    assert(!hpr_compute(next.owner, next.pin, 40, &answer, 1) && answer == 42);
    assert(!hpr_message(next.owner, next.pin, &out, 1) && out == 'a');
    if (!shutdown) {
        assert(!hpr_unpin(next.owner, next.pin) && cleaned == 2);
        backing(&old, true);
        assert(!hpr_message(next.owner, cause[0], &out, 1) && out == 'a');
        assert(!hpr_unpin(next.owner, cause[0]));
        backing(&old, false);
        assert(hpr_message(next.owner, next.pin, &out, 1) == EACCES);
    }
    retire(&next, 2);
    backing(&old, false);
    backing(&next, false);
    assert(!hirsel_core_pool_pin_pc(old.text+96, digest, &offset));
}

static void postfork(bool shutdown) {
    released = cleaned = 0;
    old = next = (Generation){0};
    distinct_pools = transfer_reply = true;
    child_drops = mmap(NULL, 4096, PROT_READ|PROT_WRITE, MAP_SHARED|MAP_ANONYMOUS, -1, 0);
    assert(child_drops != MAP_FAILED);
    start(&old, 1);
    start(&next, 2);
    uint64_t a[3], b[3], answer;
    assert(!hpr_pool_usage(old.owner, a, 3) && !hpr_pool_usage(next.owner, b, 3));
    assert(a[0] != b[0] && a[1] == 1 && b[1] == 1);
    assert(!hpr_compute_from(next.owner, next.pin, old.owner, old.pin, 37, &answer, 1) && answer == 38);
    assert(!hpr_finish_place(old.owner, old.origin));
    hpr_retire(old.slot);
    assert(cleaned == 2 && released == 1 && !*child_drops);
    backing(&old, true);
    uint8_t out;
    assert(!hpr_message(next.owner, next.pin, &out, 1) && out == 'a');
    assert(!hpr_compute(next.owner, next.pin, 40, &answer, 1) && answer == 42);
    if (!shutdown) {
        assert(!hpr_unpin(next.owner, next.pin));
        assert(hpr_unpin(next.owner, next.pin) == EACCES);
        backing(&old, false);
    }
    retire(&next, 2);
    assert(*child_drops && *child_drops != (uint64_t)getpid());
    assert(waitpid(*child_drops, NULL, WNOHANG) == -1 && errno == ECHILD);
    assert(!munmap(child_drops, 4096));
    child_drops = NULL;
    backing(&old, false);
    backing(&next, false);
    distinct_pools = false;
}

static void bound_code(void) {
    released = cleaned = 0;
    old = (Generation){0};
    start(&old, 1);
    void *code = hirsel_core_code_bind((void *)(old.data+hpr_rows*8+32));
    assert(code && !((uintptr_t)code & 1));
    void *copy = hirsel_core_code_share(code);
    hirsel_core_code_drop(code);
    assert(!hpr_finish_place(old.owner, old.origin));
    hpr_retire(old.slot);
    assert(cleaned == 2 && released == 1);
    backing(&old, true);
    HirselCoreBuffer name;
    hirsel_core_code_identity(copy, &name);
    assert(name.len == 2 && name.data[0] == 3 && name.data[1] == 'x');
    hirsel_core_code_drop(copy);
    backing(&old, false);
}

// A replacement that can't adopt its table, or fails before or after it has, ends without a trace.
// Its table and registration are released once, and the old version still answers.
static void failed_replacement(void) {
    released = cleaned = 0;
    transfer_reply = false;
    old = next = (Generation){0};
    start(&old, 1);
    for (replacement = NOT_ADOPTED; replacement <= TAKEN; replacement++) {
        uint64_t answer;
        next = (Generation){0};
        start(&next, 2);
        assert(next.swept == 1 && next.order == 1 && released == 1 && !cleaned);
        backing(&next, false);
        assert(!hpr_compute(old.owner, old.pin, 40, &answer, 1) && answer == 41);
        released = 0;
    }
    replacement = STARTS;
    retire(&old, 1);
    backing(&old, false);
}

extern uint64_t hirsel_core_secret_share(HirselCoreContext *, uint64_t);
extern void hirsel_core_secret_drop(HirselCoreContext *, uint64_t);
static int listeners[2];
static uint16_t tcp_port;

// NET-7: TCP halves become their socket again. A Unix stream's halves come back unchanged.
static uint8_t rejoin(HirselCoreContext *ctx, const HirselCoreProcessConfig *config, HirselCoreMainResult *result) {
    assert(config->grants_len == 1 && !result->kind);
    uint64_t net = config->grants[0];
    HirselCoreBuffer label = {(uint8_t *)"peer", 4, 4}, path = {(uint8_t *)"peer.sock", 9, 9};
    for (int tcp = 0; tcp < 2; tcp++) {
        HirselCoreHostOutcome s = tcp
            ? hirsel_core_host_connect(ctx, net, 0, 0, INADDR_LOOPBACK, tcp_port, 0, 0, 0, 0)
            : hirsel_core_host_connect_unix(ctx, net, &label, &path, 0, 0, 0, 0);
        assert(!s.error.tag && !s.status);
        int peer = accept4(listeners[tcp], NULL, NULL, SOCK_CLOEXEC);
        assert(peer >= 0);
        HirselCoreHostOutcome halves = hirsel_core_net_split(ctx, s.value, 0);
        assert(!halves.error.tag);
        HirselCoreHostOutcome joined = hirsel_core_net_join(ctx, halves.value, halves.written, 0);
        if (tcp) {
            assert(!joined.error.tag && joined.value == s.value);
            halves = hirsel_core_net_split(ctx, joined.value, 0);
            assert(!halves.error.tag);
        } else {
            assert(joined.error.tag == 1);
            assert(joined.value == halves.value && joined.written == halves.written);
        }
        uint8_t sent = '>', got = 0;
        HirselCoreBuffer out = {&sent, 1, 1}, none = {0}, in = {&got, 0, 1};
        assert(hirsel_core_host_send_pair(ctx, halves.written, &out, &none, 0, 0, 0, 0).written == 1);
        assert(read(peer, &got, 1) == 1 && got == '>');
        assert(write(peer, "<", 1) == 1);
        assert(hirsel_core_host_recv_bounded(ctx, halves.value, &in, 1, 0, 0, 0, 0).written == 1 && got == '<');
        hirsel_core_socket_drop(ctx, halves.value);
        hirsel_core_socket_drop(ctx, halves.written);
        assert(read(peer, &got, 1) == 0 && !close(peer));
    }
    return 0;
}

// An unread item closes its socket and gives up one of the two holds on its Secret.
static uint8_t unread(HirselCoreContext *ctx, const HirselCoreProcessConfig *config, HirselCoreMainResult *result) {
    assert(config->grants_len == 1 && !result->kind);
    uint8_t raw[] = {1, 2, 3, 4}, got;
    HirselCoreBuffer bytes = {raw, 4, 0}, policy = {(uint8_t *)"mac", 3, 0};
    uint64_t socket = hirsel_core_host_connect(ctx, config->grants[0], 0, 0, INADDR_LOOPBACK, tcp_port, 0, 0, 0, 0).value;
    uint64_t key = hirsel_core_secret_seal(ctx, &bytes, &policy, 0).value;
    int peer = accept4(listeners[1], NULL, NULL, SOCK_CLOEXEC);
    assert(socket && key && peer >= 0 && hirsel_core_secret_share(ctx, key) == key);
    const uint64_t rows[] = {0, 4, 0, 0, 8, 5, 0, 0}, cross[] = {16, (uintptr_t)rows, 2};
    uint64_t item[] = {socket, key};
    HirselCoreChannelNew c = hirsel_core_conn_new(ctx, 1, 0, cross, 16, 0);
    assert(c.sender && c.receiver && !c.status);
    HirselCoreConnSend sent = hirsel_core_conn_send(ctx, c.sender, item, 0, false);
    assert(!sent.kind && !sent.status);
    assert(recv(peer, &got, 1, MSG_DONTWAIT) == -1 && errno == EAGAIN);
    hirsel_core_client_drop(ctx, c.sender);
    assert(!hirsel_core_inbox_drop(ctx, c.receiver));
    assert(recv(peer, &got, 1, MSG_DONTWAIT) == 0 && !close(peer));
    int holds = 0;
    for (; hirsel_core_secret_share(ctx, key); holds++) {
        hirsel_core_secret_drop(ctx, key);
        hirsel_core_secret_drop(ctx, key);
    }
    assert(holds == 1);
    return 0;
}

static void joins(void) {
    struct sockaddr_un local = {.sun_family = AF_UNIX, .sun_path = "peer.sock"};
    struct sockaddr_in loopback = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    socklen_t size = sizeof loopback;
    listeners[0] = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    listeners[1] = socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
    assert(!bind(listeners[0], (void *)&local, sizeof local) && !listen(listeners[0], 1));
    assert(!bind(listeners[1], (void *)&loopback, size) && !listen(listeners[1], 1));
    assert(!getsockname(listeners[1], (void *)&loopback, &size));
    tcp_port = ntohs(loopback.sin_port);
    const HirselCoreNetRule rules[] = {
        {.ip = {.kind = HIRSEL_CORE_NET_CONNECT, .lo = INADDR_LOOPBACK, .bits = 32, .first = tcp_port, .last = tcp_port}},
        {.unix_rule = {.kind = HIRSEL_CORE_NET_UNIX, .label_len = 4, .text = (const uint8_t *)"peerpeer.sock", .text_len = 13}},
        {.unix_rule = {.kind = HIRSEL_CORE_NET_UNIX_ROOT, .label_len = 4, .text = (const uint8_t *)"peer.", .text_len = 5}},
    };
    const HirselCoreEntryRequirement net = {.kind = 1};
    const HirselCoreOsConfig launch = {.root_limit = 8 << 20, .grant_mask = 1 << 1,
        .parameters = &net, .parameters_len = 1,
        .net_rules = rules, .net_rules_len = sizeof rules / sizeof *rules};
    assert(!hirsel_core_os_run(&launch, NULL, rejoin));
    assert(!hirsel_core_os_run(&launch, NULL, unread));
    assert(!close(listeners[0]) && !close(listeners[1]) && !unlink("peer.sock"));
    puts("TCP halves rejoined, and a Unix stream's halves stayed apart and still carried bytes both ways");
}

// A provider ends with the limit that paid for it while one client's call is held
// and another's is pending. Neither client may touch the cell's memory again.
static uint64_t ended_port;

static uint8_t nothing(HirselCoreContext *ctx, void *result, void *input) {
    (void)ctx, (void)result, (void)input;
    return 0;
}

static uint8_t client(HirselCoreContext *ctx, void *result, void *input) {
    (void)input;
    HirselCoreBuffer path = {(uint8_t *)"a", 1, 0};
    HirselCoreHostOutcome got = hirsel_core_host_op(ctx, 8, ended_port, &path, 0, 0);
    *(uint64_t *)result = got.error.tag;
    return got.status;
}

static HirselCoreTask *task(HirselCoreContext *ctx, HirselCoreTaskBody body) {
    uint64_t input = 0;
    const HirselCoreTaskLayout layout = {.input = {.bytes = 8, .alignment = 8}, .result = {.bytes = 8, .alignment = 8, .logical = 8}};
    HirselCoreSpawn made = hirsel_core_spawn(ctx, 0, 1 << 16, &input, body, layout, 0);
    assert(made.task && !made.status);
    return made.task;
}

static uint8_t ended(HirselCoreContext *ctx, const HirselCoreProcessConfig *config, HirselCoreMainResult *result) {
    (void)config;
    assert(!result->kind);
    uint64_t answer = 0;
    HirselCoreTask *held = task(ctx, client), *pending = task(ctx, client);
    assert(hirsel_core_limit_enter(ctx, 1 << 20).pointer);
    HirselCoreHostOutcome port = hirsel_core_provide_dir(ctx, 0, 0);
    ended_port = port.value;
    assert(!hirsel_core_join(ctx, task(ctx, nothing), &answer, 0).kind);
    assert(hirsel_core_port_next(ctx, port.written, 0).written == 1);
    hirsel_core_limit_exit(ctx);
    for (int i = 0; i < 64; i++) {
        void *reused = hirsel_core_alloc(ctx, NULL, 136, 8, 448, false, 0).pointer;
        assert(reused);
        memset(reused, 0xff, 136);
    }
    hirsel_core_cancel(ctx, held);
    HirselCoreJoin stopped = hirsel_core_join(ctx, held, &answer, 0);
    assert(stopped.kind == 2);
    hirsel_core_causes_drop(stopped.causes);
    assert(!hirsel_core_join(ctx, pending, &answer, 0).kind && answer == 4);
    return 0;
}

static void ends(void) {
    const HirselCoreOsConfig launch = {.root_limit = 8 << 20};
    assert(!hirsel_core_os_run(&launch, NULL, ended));
    puts("a provider that ended under two waiting clients refused one and let the other be cancelled");
}

int main(void) {
    start(&old, 1);
    uint64_t answer;
    assert(!hpr_compute(old.owner, old.pin, 40, &answer, 1) && answer == 41);
    assert(hpr_compute(old.owner, old.pin, 99, &answer, 1) == ETIMEDOUT);
    start(&next, 2);
    uint64_t a[3], b[3], literal, cause, held;
    assert(!hpr_pool_usage(old.owner, a, 3) && !hpr_pool_usage(next.owner, b, 3));
    assert(a[0] && a[0] == b[0] && a[1] == 2 && a[2] == 3072);
    uint8_t out = 0;
    assert(hpr_literal(old.owner, old.pin, next.origin, &out, 1) == EACCES && !out);
    assert(hpr_finish_place(next.owner, old.origin) == EACCES && !released);
    assert(!hpr_literal(old.owner, old.pin, old.origin, &out, 1) && out == 'a');
    assert(!hpr_escape(old.owner, old.origin, old.pin, next.owner, 0, &literal, 1));
    HirselCoreCause recorded = {.message={(void *)(old.data+hpr_rows*8+8), 1, 0}, .site=99};
    assert(hpr_escape_message(next.owner, next.origin, next.pin, old.owner, recorded.message.data, recorded.message.len, recorded.message.capacity, &cause) == EACCES);
    assert(!hpr_escape_message(old.owner, old.origin, old.pin, next.owner, recorded.message.data, recorded.message.len, recorded.message.capacity, &cause));
    assert(hpr_transfer_held(old.owner, old.origin, old.pin, next.owner, next.held[0], &held) == EACCES);
    assert(!hpr_transfer_held(old.owner, old.origin, old.pin, next.owner, old.held[0], &held));
    assert(!hpr_finish_place(old.owner, old.origin));
    hpr_retire(old.slot);
    assert(cleaned == 1 && released == 1);
    backing(&old, true);
    assert(!hpr_compute(next.owner, next.pin, 40, &answer, 1) && answer == 42);
    assert(hpr_drop_escape(old.owner, held) == EACCES);
    assert(!hpr_inspect_escape(next.owner, literal, &out, 1) && out == 'a');
    assert(!hpr_drop_escape(next.owner, literal));
    assert(!hpr_inspect_escape(next.owner, cause, &out, 1) && out == 'a');
    assert(!hpr_drop_escape(next.owner, cause));
    backing(&old, true);
    assert(!hpr_compute(next.owner, next.pin, 40, &answer, 1) && answer == 42);
    assert(!hpr_drop_escape(next.owner, held) && cleaned == 2);
    assert(hpr_drop_escape(next.owner, held) == EACCES);
    backing(&old, false);
    assert(!hpr_literal(next.owner, next.pin, next.origin, &out, 1) && out == 'b');
    retire(&next, 2);
    assert(released == 2);
    puts("shared worker, timed out infinite call, 41 to 42, escaping literal, cause and Held, four LIFO cleanups, /proc/self/maps and fd reclaimed");
    automatic(false);
    automatic(true);
    postfork(false);
    postfork(true);
    puts("post-fork Held across two pools, child cleanup and reap on explicit drop and shutdown");
    bound_code();
    puts("code.bind and code.share retain a retired Place descriptor through final code.drop");
    failed_replacement();
    puts("four replacements that failed to start left the old version answering");
    joins();
    puts("automatic cross-Place literal, cause and Held, 41 to 42, checkout drop and shutdown reclaimed both bands and fds");
    ends();
}
