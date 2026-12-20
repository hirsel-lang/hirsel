#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

typedef struct { const char *name; size_t length; } View;
typedef struct { View name; uintptr_t address; } Symbol;
typedef uint64_t (*Entry)(void);
typedef struct { uint64_t size; uint8_t digest[32], key[32], raw[4760]; } Frame;

extern uint64_t hirsel_pack_open_pool(View);
extern long hirsel_core_pool_admit(uint64_t, const void *, size_t, const void *, void *);
extern long hirsel_core_pool_evict(uint64_t, const void *);
extern uint8_t hirsel_core_code_load(uint64_t, const void *, const void *, const void *, uint8_t, void **, uint64_t *, void *);
extern void *hirsel_core_code_slot_new(uint64_t);
extern void hirsel_core_code_slot_drop(void *);
extern void hirsel_core_code_drop(void *);
extern void *hirsel_core_code_bind(void *);
extern void hirsel_core_code_identity(void *, uintptr_t *);
extern uint8_t hirsel_core_code_revision(void *, uintptr_t *);
extern uintptr_t hirsel_core_pool_pin_pc(uintptr_t, void *, uint64_t *);
extern void hirsel_core_pool_unpin(uintptr_t);
extern uint8_t hirsel_core_code_activate(void *, uint64_t, void *, uint64_t *);
extern Entry hirsel_core_code_dispatch_begin(void *, uint64_t *);
extern void hirsel_core_code_dispatch_end(uint64_t);
extern int hirsel_core_slab_main(int, const char **, const Symbol *, size_t);
extern long hirsel_core_slab_install(const void *, size_t, const Symbol *, size_t, void *);

static uint8_t member[32] = {4}, sig[32] = {5};

static void *load(uint64_t pool, Frame *f) {
    uint8_t key[32] = {0};
    void *h = NULL;
    assert(f->size == sizeof f->raw);
    f->raw[369] ^= 1;
    assert(hirsel_core_pool_admit(pool, f->raw, f->size, f->digest, key) == -EBADMSG);
    f->raw[369] ^= 1;
    assert(hirsel_core_code_load(pool, f->key, member, sig, 0, &h, NULL, NULL) == 1 && !h);
    assert(!hirsel_core_pool_admit(pool, f->raw, f->size, f->digest, key));
    assert(!memcmp(key, f->key, 32));
    assert(hirsel_core_code_load(pool, key, member, member, 0, &h, NULL, NULL) == 6 && !h);
    assert(hirsel_core_code_load(pool, key, member, sig, 1, &h, NULL, NULL) == 6 && !h);
    assert(!hirsel_core_code_load(pool, key, member, sig, 0, &h, NULL, NULL) && h);
    return h;
}

int main(void) {
    Frame f[2];
    assert(fread(f, sizeof *f, 2, stdin) == 2);
    uint64_t pool = hirsel_pack_open_pool((View){"a\0b",3});
    assert(pool && pool == hirsel_pack_open_pool((View){"a\0b",3}));
    uint64_t other = hirsel_pack_open_pool((View){"a",1});
    assert(other && other != pool && !hirsel_core_code_slot_new(0));
    void *slot = hirsel_core_code_slot_new(pool), *wrong = hirsel_core_code_slot_new(other);
    uint64_t version = 0, old = 0, next = 0;
    assert(slot && wrong && !hirsel_core_code_dispatch_begin(slot, &old));
    void *first = load(pool, &f[0]);
    assert(hirsel_core_code_activate(wrong, 0, first, &version) == 1 && !version);
    assert(!hirsel_core_code_activate(slot, 0, first, &version) && version == 1);
    hirsel_core_code_drop(first);
    Entry a = hirsel_core_code_dispatch_begin(slot, &old);
    assert(a && a() == 41 && old);
    assert(mprotect((void *)a, 4096, PROT_READ|PROT_WRITE) == -1 && errno == EACCES);
    void *second = load(pool, &f[1]);
    assert(hirsel_core_code_activate(slot, 0, second, &version) == 2 && version == 1);
    assert(!hirsel_core_code_activate(slot, 1, second, &version) && version == 2);
    hirsel_core_code_drop(second);
    Entry b = hirsel_core_code_dispatch_begin(slot, &next);
    assert(!hirsel_core_pool_evict(pool, f[0].key) && !hirsel_core_pool_evict(pool, f[1].key));
    hirsel_core_code_slot_drop(slot);
    hirsel_core_code_slot_drop(wrong);
    assert(a() == 41 && b && b() == 42);
    hirsel_core_code_dispatch_end(old);
    unsigned char mapped;
    assert(mincore((void *)a, 1, &mapped) == -1 && errno == ENOMEM);
    assert(b() == 42);
    hirsel_core_code_dispatch_end(next);
    assert(mincore((void *)b, 1, &mapped) == -1 && errno == ENOMEM);
    puts("HIRMOD: authenticated roots and keys, signature and pool refusals, 41 -> 42, pins drain after eviction");
    for (int privileged = 0; privileged <= 1; ++privileged) {
        uint64_t size, offset;
        uint8_t digest[32], key[32], out[32], raw[8192];
        assert(fread(&size, 8, 1, stdin) == 1 && size <= sizeof raw);
        assert(fread(digest, 32, 1, stdin) == 1 && fread(key, 32, 1, stdin) == 1);
        assert(fread(raw, size, 1, stdin) == 1);
        long rc = hirsel_core_pool_admit(pool, raw, size, digest, out);
        if (privileged) {
            assert(rc == -EINVAL);
            continue;
        }
        assert(!rc && !memcmp(key, out, 32));
        void *code = NULL;
        assert(!hirsel_core_code_load(pool, key, member, sig, 0, &code, NULL, NULL));
        uintptr_t *header = code;
        Entry entry = (Entry)((uintptr_t)code + header[0]);
        assert(entry() == 43);
        uintptr_t pin = hirsel_core_pool_pin_pc((uintptr_t)entry + 1, out, &offset);
        assert(pin && offset == 1 && !memcmp(out, digest, 32));
        assert(!hirsel_core_pool_evict(pool, key));
        void *bound = hirsel_core_code_bind((void *)header[1]);
        assert(bound && !((uintptr_t)bound & 1));
        hirsel_core_code_drop(code);
        uintptr_t view[3];
        hirsel_core_code_identity(bound, view);
        assert(view[1] == 2 && !view[2] && !memcmp((void *)view[0], "\003M", 2));
        assert(hirsel_core_code_revision(bound, view) && view[1] == 32 && *(uint8_t *)view[0] == 9);
        hirsel_core_code_drop(bound);
        assert(entry() == 43);
        hirsel_core_pool_unpin(pin);
        assert(mincore((void *)entry, 1, &mapped) == -1 && errno == ENOMEM);
    }
    puts("HIRMOD: filtered imports, relocated descriptor, identity, revision and PC pin after eviction");

    unsigned char script[4096];
    size_t n = fread(script, 1, sizeof script, stdin);
    assert(n > 56 && n < sizeof script && feof(stdin));
    char field[9] = {0};
    memcpy(field, script + 24, 8);
    unsigned int offset;
    assert(sscanf(field, "%x", &offset) == 1 && offset + 56 < n);
    FILE *file = fopen("script", "wx");
    assert(file && fwrite(script, 1, n, file) == n && !fclose(file));
    const char *argv[] = {"host", "script", "arg", NULL};
    Symbol sym = {{"answer",6},40};
    assert(hirsel_core_slab_main(3, argv, NULL, 0) == 103);
    assert(hirsel_core_slab_main(3, argv, &sym, 1) == 44);
    uint64_t out[5] = {0};
    for (size_t size = 0; size < n - offset; ++size)
        assert(hirsel_core_slab_install(script+offset, size, &sym, 1, out) == -EINVAL);
    assert(!hirsel_core_slab_install(script+offset, n-offset, &sym, 1, out));
    assert(!(out[2] % 8192) && !(out[3] % 16384) && out[4] == out[2]);
    assert(!munmap((void *)out[0], out[1]));
    puts("HIRSLAB: aligned data, RIP relocation, import addend, argv, truncated images refused");
}
