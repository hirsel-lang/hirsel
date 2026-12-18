#define _POSIX_C_SOURCE 200809L
#include <assert.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

#ifdef NDEBUG
#error assertions required
#endif

extern void *hirsel_kernel_split_key(void *);
extern void *hirsel_kernel_split_tail(void *, void *);
extern void *hirsel_kernel_split_payer(const void *);
extern void *hirsel_kernel_split_free(void *);

struct slot {
    void *payer;
    _Atomic unsigned char owners;
    uintptr_t back;
    unsigned char key[16];
    uintptr_t distance;
    unsigned char tail[160];
};

_Static_assert(offsetof(struct slot, owners) == 8 && offsetof(struct slot, key) == 24 &&
               offsetof(struct slot, tail) == 48 && sizeof(struct slot) == 208, "split layout");

struct sample {
    uint64_t before;
    struct slot s;
    uint64_t after;
    atomic_int paid[2];
    atomic_int released;
};

static void payload(const struct sample *p) {
    const unsigned char *bytes = (const unsigned char *) &p->s;
    assert(p->before == 17 && p->after == 19);
    for (size_t i = 9; i < 16; ++i) assert(bytes[i] == 0xa5);
    for (size_t i = 0; i < 16; ++i) assert(p->s.key[i] == 0xa5);
    for (size_t i = 0; i < 160; ++i) assert(p->s.tail[i] == 0xa5);
}

static void init(struct sample *p) {
    p->before = 17;
    p->after = 19;
    atomic_init(&p->paid[0], 0);
    atomic_init(&p->paid[1], 0);
    atomic_init(&p->released, 0);
    struct slot *s = &p->s;
    memset(s, 0xa5, sizeof *s);
    s->payer = &p->before;
    assert(hirsel_kernel_split_key(s->key) == s->key);
    assert(s->owners == 1 && s->back == 0 && s->distance == 24);
    assert(s->payer == &p->before && !hirsel_kernel_split_payer(s->key));
}

static void claim(struct sample *p) {
    init(p);
    struct slot *s = &p->s;
    assert(hirsel_kernel_split_tail(s->key, &p->paid[1]) == s->tail);
    assert(s->owners == 7 && s->payer == &p->paid[1]);
    assert(!hirsel_kernel_split_tail(s->key, &p->before));
    assert(!hirsel_kernel_split_payer(s->key));
    assert(hirsel_kernel_split_payer(s->tail) == &p->paid[1]);
}

static void settle(struct sample *p, int tail) {
    void *range = tail ? p->s.tail : p->s.key;
    void *payer = hirsel_kernel_split_payer(range);
    assert(payer == (tail ? &p->paid[1] : NULL));
    atomic_int *account = payer ? payer : &p->paid[0];
    assert(!atomic_exchange_explicit(account, tail ? 160 : 16, memory_order_relaxed));
    void *base = hirsel_kernel_split_free(range);
    if (base) {
        assert(base == p->s.key);
        assert(atomic_load_explicit(&p->paid[0], memory_order_relaxed) == 16);
        assert(atomic_load_explicit(&p->paid[1], memory_order_relaxed) == 160);
        assert(!atomic_exchange(&p->released, 1));
    }
}

static struct sample batch[512];
static pthread_barrier_t ready;

static void *race(void *arg) {
    for (size_t i = 0; i < sizeof batch / sizeof *batch; ++i) {
        int status = pthread_barrier_wait(&ready);
        assert(status == 0 || status == PTHREAD_BARRIER_SERIAL_THREAD);
        settle(&batch[i], arg != NULL);
    }
    return NULL;
}

int main(void) {
    struct sample p;
    init(&p);
    assert(hirsel_kernel_split_free(p.s.key) == p.s.key && p.s.owners == 0);
    payload(&p);
    for (int first = 0; first < 2; ++first) {
        claim(&p);
        settle(&p, first);
        assert(!p.released && !p.paid[!first] && p.s.owners == (first ? 5 : 6));
        if (first) assert(!hirsel_kernel_split_tail(p.s.key, &p.before));
        settle(&p, !first);
        assert(p.released && p.s.owners == 4 && p.s.payer == &p.paid[1]);
        payload(&p);
    }
    for (size_t i = 0; i < sizeof batch / sizeof *batch; ++i) claim(&batch[i]);
    pthread_t thread;
    assert(!pthread_barrier_init(&ready, NULL, 2));
    assert(!pthread_create(&thread, NULL, race, &ready));
    race(NULL);
    assert(!pthread_join(thread, NULL));
    assert(!pthread_barrier_destroy(&ready));
    for (size_t i = 0; i < sizeof batch / sizeof *batch; ++i) {
        assert(batch[i].released && batch[i].s.owners == 4);
        payload(&batch[i]);
    }
}
