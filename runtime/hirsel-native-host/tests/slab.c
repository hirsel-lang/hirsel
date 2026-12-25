#define _GNU_SOURCE
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <stdlib.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <sys/stat.h>
#include <unistd.h>

typedef struct { const char *name; size_t length; uintptr_t address; } Symbol;
extern int hirsel_core_slab_main(int, const char **, const Symbol *, size_t);
extern const uint64_t *hirsel_core_slab_identity(void);
extern long hirsel_core_slab_install(const void *, size_t, const Symbol *, size_t, void *);
static struct stat held;
static int entered;
static int check(int argc, const char **argv) {
    char comm[16];
    const uint64_t *id = hirsel_core_slab_identity();
    assert(id && id[0] == held.st_dev && id[1] == held.st_ino);
    assert(((const char *)(id + 7))[0] == '/' && strstr((const char *)(id + 7),"/slab-test"));
    assert(!prctl(PR_GET_NAME,comm) && !strcmp(comm,"slab-test"));
    assert(argc == 2 && !strcmp(argv[0],"./slab-test") && !strcmp(argv[1],"guest") && !argv[2]);
    ++entered;
    return 44;
}

/* Each section starts at its own alignment, on pages of its own, inside the mapping. */
typedef struct { uint64_t base, size, text, data, entry; } Image;
static void sections(void) {
    const uint32_t page = getpagesize();
    const uint32_t aligns[] = {1,8,page/2,page,2*page,16*page};
    const uint32_t texts[] = {4,page-4,page,page+4}, datas[] = {0,1,page-1,page,page+1};
    const uint32_t odd[] = {0,3,page-1,page+1,3*page,UINT32_MAX};
    uint8_t *raw = calloc(1,56+2*(size_t)(page+4));
    assert(raw);
#define COUNT(a) (sizeof(a)/sizeof *(a))
    for (size_t i=0; i<COUNT(aligns)*COUNT(aligns)*COUNT(texts)*COUNT(datas); ++i) {
        const uint32_t ta = aligns[i%6], da = aligns[i/6%6], nt = texts[i/36%4], nd = datas[i/144];
        const size_t n = 56+(size_t)nt+nd;
        uint32_t head[14] = {0,0,0,ta,da,nt-4,nt,nd};
#ifdef __aarch64__
        head[2] = 1;
#endif
        memcpy(head,"HIRSLAB\2",8);
        memcpy(raw,head,56);
        for (size_t k=56; k<n; ++k) raw[k] = (uint8_t)(k*31+k/251);
        Image got = {0};
        assert(!hirsel_core_slab_install(raw,n,NULL,0,&got));
        const uint64_t text_end = (got.text+nt+page-1)/page*page;
        assert(got.text >= got.base && got.text%ta == 0 && got.data%da == 0 && got.data%8 == 0);
        assert(text_end <= got.data && got.data+nd <= got.base+got.size && got.entry == got.text+nt-4);
        assert(!memcmp((void *)got.text,raw+56,nt) && !memcmp((void *)got.data,raw+56+nt,nd));
        assert(!munmap((void *)got.base,got.size));
        for (size_t k=0; k<COUNT(odd); ++k) for (int field=3; field<5; ++field) {
            memcpy(raw+4*field,odd+k,4);
            assert(hirsel_core_slab_install(raw,n,NULL,0,&got) == -22);
            memcpy(raw+4*field,head+field,4);
        }
        /* The entry, then each length and the symbols, past the end of the image. */
        for (int field=5; field<14; ++field) {
            const uint32_t past[] = {field == 5 ? nt : head[field]+1, UINT32_MAX-3, UINT32_MAX};
            for (size_t k=0; k<COUNT(past); ++k) {
                memcpy(raw+4*field,past+k,4);
                assert(hirsel_core_slab_install(raw,n,NULL,0,&got) == -22);
            }
            memcpy(raw+4*field,head+field,4);
        }
    }
#undef COUNT
    free(raw);
}

int main(void) {
    sections();
    const char *args[] = {"host","./slab-test","guest",NULL};
    Symbol sym = {"answer",6,(uintptr_t)&check - 1};
    const char script[] = "#!/bin/sh\n# hirsel slab 00000038\nexec '/host' \"$0\" \"$@\"\n";
    _Static_assert(sizeof script - 1 == 56, "script offset");
#ifdef __aarch64__
    const uint8_t code[] = {0x10,0,0,0x90, 0x10,2,0x40,0xf9, 0,2,0x1f,0xd6};
    const uint32_t fix[] = {0,4,8,0, 4,6,8,0};
    const int target = 1;
#else
    const uint8_t code[] = {0xff,0x25,0,0,0,0};
    const uint32_t fix[] = {2,3+4*256,8,0};
    const int target = 0;
#endif
    const uint32_t header[] = {target,8192,16384,0,sizeof code,8,7,16,sizeof fix,0,0,0};
    const uint32_t word[] = {8,0,1,0};
    uint8_t raw[256] = "HIRSLAB\2";
    size_t n = 8;
#define ADD(a) do { memcpy(raw+n,a,sizeof(a)); n += sizeof(a); } while (0)
    ADD(header);
    ADD(code);
    n += 8;
    ADD("answer");
    ADD(word);
    ADD(fix);
    assert(hirsel_core_slab_main(1,args,&sym,1) == 103);
    assert(hirsel_core_slab_main(3,args,&sym,1) == 103);
    FILE *f = fopen(args[1],"wx");
    assert(f && fwrite(script,1,56,f)==56 && fwrite(raw,1,n,f)==n && !fclose(f));
    assert(!stat(args[1],&held));
    assert(hirsel_core_slab_main(3,args,NULL,0) == 103 && !entered);
    uint64_t result[5];
    for (size_t i=0;i<n;++i) assert(hirsel_core_slab_install(raw,i,&sym,1,result) == -22);
    raw[8] ^= 1;
    assert(hirsel_core_slab_install(raw,n,&sym,1,result) == -22);
    assert(hirsel_core_slab_main(3,args,&sym,1) == 44 && entered == 1 && !hirsel_core_slab_identity());
    assert(!truncate(args[1],56) && hirsel_core_slab_main(3,args,&sym,1) == 103 && entered == 1);
    assert(!unlink(args[1]));
    puts("HIRSLAB relocation, pinned file, process name, shifted argv and status 103 passed");
}
