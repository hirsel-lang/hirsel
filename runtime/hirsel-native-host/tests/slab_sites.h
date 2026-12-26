#include <assert.h>
#include <stdint.h>
#include <string.h>
#include <sys/mman.h>

typedef struct { const char *name; size_t length; uintptr_t address; } Symbol;
typedef struct { uint64_t base, size, text, data, entry; } Image;
extern long hirsel_core_slab_install(const void *, size_t, const Symbol *, size_t, void *);

/* Every site for each record kind, behind a valid record on the last data word.
   A record may write only whole words after the import slots. */
static void slab_sites(void) {
    enum { TEXT = 8, DATA = 32, WORD = 0 };
    static const Symbol symbols[] = {{"a",1,0x1111},{"b",1,0x2222}};
    static const uint32_t kinds[] = {WORD,1,2,7};
    for (uint32_t count=0; count<3; ++count) for (int k=0; k<4; ++k) {
        const uint32_t kind = kinds[k], slots = 8*count, total = slots+DATA;
        if (kind == WORD && !count) continue;
        for (uint32_t i=0; i<total+16; ++i) {
            const uint32_t site = i<total+8 ? i : UINT32_MAX-(i-total-8);
            const uint32_t sites[] = {total-8,site};
            const uint32_t tag = kind == WORD ? count-1 : kind;
            uint32_t head[14] = {0,0,0,8,8,0,TEXT,DATA,2*count,0,0,0,0,0};
#ifdef __aarch64__
            head[2] = 1;
#endif
            head[kind == WORD ? 9 : 11] = 32;
            uint8_t raw[256], want[2*8+DATA];
            memcpy(head,"HIRSLAB\2",8);
            memcpy(raw,head,56);
            size_t n = 56;
            for (; n<56+TEXT+DATA; ++n) raw[n] = (uint8_t)(n*37);
            memcpy(raw+n,"a\0b",2*count);
            n += 2*count;
            for (int r=0; r<2; ++r, n+=16) {
                const uint32_t record[] = {sites[r],tag,4,0};
                memcpy(raw+n,record,16);
            }
            Image got = {0};
            const long rc = hirsel_core_slab_install(raw,n,symbols,2,&got);
            const uint64_t room = kind == WORD ? total : total-8;
            if (site < slots || (uint64_t)site+8 > room) {
                assert(rc == -22 && !got.base && !got.data);
                continue;
            }
            assert(!rc);
            for (uint32_t s=0; s<count; ++s) {
                const uint64_t address = symbols[s].address;
                memcpy(want+8*s,&address,8);
            }
            memcpy(want+slots,raw+56+TEXT,DATA);
            for (int r=0; r<2; ++r) {
                const uint64_t value = 4 + (kind == WORD ? symbols[tag].address
                    : kind == 2 ? got.data : kind == 1 ? got.text : got.text-got.data-sites[r]);
                memcpy(want+sites[r],&value,8);
            }
            assert(!memcmp((void *)got.data,want,total));
            assert(!memcmp((void *)got.text,raw+56,TEXT));
            assert(!munmap((void *)got.base,got.size));
        }
    }
}
