#define _GNU_SOURCE
#include "hirsel_rt.h"
#include "pool_rows.h"
#include <assert.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
#include <string.h>
#include <sys/mman.h>

typedef uint64_t Word;
typedef struct { const char *name; size_t len; } Name;
typedef struct { Word present, value; } Address;
typedef Word (*Entry)(void);
typedef struct { Word size; uint8_t digest[32], key[32], raw[262144]; } Frame;
extern Word hirsel_pack_open_pool(Name);
extern Address __hirsel_pool_address(uint32_t, Word);
extern long hirsel_core_pool_admit(Word,const void *,size_t,const void *,void *);
extern long hirsel_core_pool_evict(Word,const void *);
extern uint8_t hirsel_core_code_load(Word,const void *,const void *,const void *,uint8_t,Word *,Word *,void *);
extern Word hirsel_core_code_slot_new(Word);
extern void hirsel_core_code_slot_drop(Word);
extern void hirsel_core_code_drop(Word);
extern Word hirsel_core_code_bind(Word);
extern void hirsel_core_code_identity(Word, Word *);
extern uint8_t hirsel_core_code_revision(Word, Word *);
extern uint8_t hirsel_core_code_activate(Word,Word,Word,Word *);
extern Entry hirsel_core_code_dispatch_begin(Word,Word *);
extern void hirsel_core_code_dispatch_end(Word);
extern Word hirsel_core_pool_pin_pc(Word,void *,Word *);
extern void hirsel_core_pool_unpin(Word);
extern void hirsel_core_data_decode(void);
void hirsel_data_decode_component(void *call,void *out) { (void)call; (void)out; assert(0); }
static Word pool;
static const uint8_t member[32] = {4}, signature[32] = {5};
static unsigned runs;
static uint8_t root(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    (void)out;
    const Word *handles = cfg->grants;
    assert(ctx && cfg->grants_len == 2 && handles[0] == pool && handles[1] && handles[1] != pool);
    ++runs;
    return 0;
}
static Word resolve_pool(HirselCoreView v) {
    return hirsel_pack_open_pool((Name){(const char *)v.data, v.len});
}
static void admission_bounds(const Frame *f) {
    uint8_t key[32], untouched[32];
    memset(untouched, 0x5a, sizeof untouched);
    memcpy(key, untouched, sizeof key);
    for (size_t left = 0; left < 32; ++left) {
        void *partial = (void *)(UINTPTR_MAX - left);
        assert(hirsel_core_pool_admit(pool, partial, f->size, f->digest, key) == -EINVAL);
        assert(hirsel_core_pool_admit(pool, f->raw, f->size, partial, key) == -EINVAL);
        assert(hirsel_core_pool_admit(pool, f->raw, f->size, f->digest, partial) == -EINVAL);
    }
    const size_t page = getpagesize(), span = (f->size + page - 1) / page * page;
    uint8_t *base = mmap(NULL, span + page, PROT_READ | PROT_WRITE,
                         MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    assert(base != MAP_FAILED && !mprotect(base + span, page, PROT_NONE));
    const size_t cuts[] = {0, 1, 175, 176, 177, 207, 208, 209, f->size / 2, f->size - 1};
    for (size_t i = 0; i < sizeof cuts / sizeof *cuts; ++i) {
        size_t n = cuts[i];
        uint8_t *raw = base + span - n;
        if (n) memcpy(raw, f->raw, n);
        assert(hirsel_core_pool_admit(pool, raw, n, f->digest, key) ==
               (n < 176 ? -EINVAL : -EBADMSG));
    }
    assert(!munmap(base, span + page));
    assert(!memcmp(key, untouched, sizeof key));
}

static Word load(Frame *f) {
    uint8_t key[32];
    Word h = 0;
    f->raw[369] ^= 1;
    assert(hirsel_core_pool_admit(pool,f->raw,f->size,f->digest,key) == -EBADMSG);
    f->raw[369] ^= 1;
    assert(hirsel_core_code_load(pool,f->key,member,signature,0,&h,NULL,NULL) == 1 && !h);
    assert(!hirsel_core_pool_admit(pool,f->raw,f->size,f->digest,key) && !memcmp(key,f->key,32));
    assert(hirsel_core_code_load(pool,key,member,member,0,&h,NULL,NULL) == 6 && !h);
    assert(!hirsel_core_code_load(pool,key,member,signature,0,&h,NULL,NULL) && h);
    return h;
}

int main(void) {
    Name names[] = {{"a\0b",3},{"a",1}};
    HirselCoreView views[] = {{(const uint8_t *)"a\0b",3},{(const uint8_t *)"a",1}};
    pool = hirsel_pack_open_pool(names[0]);
    Word other = hirsel_pack_open_pool(names[1]);
    assert(pool && other && pool != other && hirsel_pack_open_pool(names[0]) == pool);
    const HirselCoreLoaderGrants loaders = {views,2,resolve_pool};
    HirselCoreEntryRequirement requirements[] = {{16,0},{16,1}};
    HirselCoreOsConfig os = {.root_limit=65536,.parameters=requirements,.parameters_len=2,.loaders=&loaders};
    assert(!hirsel_core_os_run(&os,NULL,root) && runs == 1);
    uint8_t tape_pin[32] = {1};
    assert(!setenv("HIRSEL_RECORD","loader.htb",1));
    assert(hirsel_core_os_run_recording(&os,NULL,NULL,root,"test",tape_pin,tape_pin)==103);
    assert(access("loader.htb",F_OK)==-1 && errno==ENOENT && runs==1);
    assert(hirsel_core_os_replay(&os,NULL,NULL,root,"loader.htb",1,"test",tape_pin,tape_pin,NULL,NULL)==2 && runs==1);
    requirements[1].index = 2;
    assert(hirsel_core_os_run(&os,NULL,root) == 103 && runs == 1);
    for (unsigned i=0;i<=ROW_COUNT+1;++i) {
        Address a = __hirsel_pool_address(i,123);
        if (i==row_hirsel_core_data_decode) assert(a.present && a.value==123);
        if (i==row_hirsel_core_adopt_bindings || i==row_hirsel_core_describe_emit ||
            i==row_hirsel_core_exec_narrow || i==row_hirsel_core_foreign_cleanup || i>=ROW_COUNT)
            assert(!a.present && !a.value);
        if (i==row_hirsel_core_alloc || i==row_hirsel_core_check_cancel ||
            i==row_hirsel_core_xxh3_short || i==row_roundf)
            assert(a.present && a.value);
    }
    Frame frames[4];
#ifdef __aarch64__
    int sets = 2;
#else
    int sets = 1;
#endif
    while (sets--) for (size_t i=0;i<sizeof frames / sizeof *frames;++i) {
        Frame *f = frames+i;
        assert(fread(f,1,72,stdin)==72 && f->size<=sizeof f->raw && f->size>369);
        assert(fread(f->raw,1,f->size,stdin)==f->size);
    }
    uint8_t key[32];
    assert(hirsel_core_pool_admit(pool,frames[3].raw,frames[3].size,frames[3].digest,key) == -EINVAL);
    assert(hirsel_core_pool_admit(pool,frames[2].raw,frames[2].size,frames[2].digest,key) == -EINVAL);
    assert(hirsel_core_pool_admit(pool,key,67108865,key,key) == -EINVAL);
    Word slot = hirsel_core_code_slot_new(pool), wrong = hirsel_core_code_slot_new(other);
    Word version = 0, old = 0, next = 0;
    assert(slot && wrong && !hirsel_core_code_slot_new(0));
    admission_bounds(&frames[0]);
    admission_bounds(&frames[1]);
    Word first = load(frames);
    Word desc = ((Word *)first)[1];
    Word *slots = (Word *)(desc - ROW_COUNT * sizeof(Word));
    assert(slots[row_hirsel_core_alloc] == (Word)hirsel_core_alloc);
    assert(slots[row_hirsel_core_check_cancel] == (Word)hirsel_core_check_cancel);
    assert(slots[row_hirsel_core_data_decode] == (Word)hirsel_core_data_decode);
    assert(slots[row_hirsel_core_xxh3_short] == (Word)hirsel_core_xxh3_short);
    assert(hirsel_core_code_activate(wrong,0,first,&version)==1 && !version);
    assert(!hirsel_core_code_activate(slot,0,first,&version) && version==1);
    hirsel_core_code_drop(first);
    Entry a = hirsel_core_code_dispatch_begin(slot,&old);
    assert(a && a()==41 && old);
    assert(mprotect((void *)a,4096,PROT_READ|PROT_WRITE)==-1 && errno==EACCES);
    Word second = load(frames+1);
    assert(hirsel_core_code_activate(slot,0,second,&version)==2 && version==1);
    assert(!hirsel_core_code_activate(slot,1,second,&version) && version==2);
    hirsel_core_code_drop(second);
    Entry b = hirsel_core_code_dispatch_begin(slot,&next);
    assert(!hirsel_core_pool_evict(pool,frames[0].key) && !hirsel_core_pool_evict(pool,frames[1].key));
    hirsel_core_code_slot_drop(slot);
    hirsel_core_code_slot_drop(wrong);
    Word off, info[3], pin = hirsel_core_pool_pin_pc((Word)a+1,key,&off);
    assert(pin && off==1 && !memcmp(key,frames[0].digest,32));
    Word bound = hirsel_core_code_bind(desc);
    assert(bound && !(bound&1));
    hirsel_core_code_identity(bound,info);
    assert(info[1]==2 && !memcmp((void *)info[0],"\003M",2));
    assert(hirsel_core_code_revision(bound,info) && info[1]==32 && *(uint8_t *)info[0]==9);
    hirsel_core_code_drop(bound);
    assert(a()==41 && b && b()==42);
    hirsel_core_code_dispatch_end(old);
    assert(a()==41);
    hirsel_core_pool_unpin(pin);
    hirsel_core_code_dispatch_end(next);
    assert(!hirsel_core_pool_pin_pc((Word)a,key,&off) && !hirsel_core_pool_pin_pc((Word)b,key,&off));
    puts("Loader table, filtered rows, FORM binding, authenticated HIRMOD, pool isolation and pinned dispatch passed");
}
