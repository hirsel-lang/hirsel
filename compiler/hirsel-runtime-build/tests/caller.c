// Only the consumer test uses C. No harness symbols enter the runtime object.
#include <assert.h>
#include <pthread.h>
#include <stdint.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

typedef uint64_t word;
extern word hirsel_core_mix(word, word, word, word, word, word, word);
extern word hirsel_core_pid(void);
extern word hirsel_core_page(void);
extern void hirsel_core_copy(word, word, word);
extern word hirsel_core_sum(word, word);

static word observed;
void observe(word x) { observed = x; }
word weighted(word a, word b, word c, word d, word e, word f, word g) {
    return a + 10*b + 100*c + 1000*d + 10000*e + 100000*f + 1000000*g;
}

#define CHECK(W) \
    extern void hirsel_core_set##W(word, word); \
    extern word hirsel_core_get##W(word); \
    extern void hirsel_core_store##W(word, word); \
    extern word hirsel_core_load##W(word); \
    extern word hirsel_core_cas##W(word, word, word); \
    extern word hirsel_core_add##W(word, word); \
    extern word hirsel_core_sub##W(word, word); \
    extern word hirsel_core_and##W(word, word); \
    extern word hirsel_core_or##W(word, word); \
    extern word hirsel_core_xor##W(word, word); \
    extern word hirsel_core_swap##W(word, word); \
    static void check##W(void) { \
        word x = UINT64_MAX, p = (word)&x, mask = UINT64_MAX >> (64 - W); \
        hirsel_core_set##W(p, 0); \
        assert(x == ~mask && hirsel_core_get##W(p) == 0); \
        hirsel_core_store##W(p, UINT64_MAX); \
        assert(hirsel_core_load##W(p) == mask); \
        assert(hirsel_core_cas##W(p, 2, 8) == mask); \
        assert(hirsel_core_cas##W(p, mask, 8) == mask); \
        assert(hirsel_core_add##W(p, 4) == 8); \
        assert(hirsel_core_sub##W(p, 3) == 12); \
        assert(hirsel_core_and##W(p, 3) == 9); \
        assert(hirsel_core_or##W(p, 8) == 1); \
        assert(hirsel_core_xor##W(p, 2) == 9); \
        assert(hirsel_core_swap##W(p, 7) == 11); \
        assert(x == (~mask | 7)); \
    }
CHECK(8)
CHECK(16)
CHECK(32)
CHECK(64)

static void *increment(void *p) {
    for (int i = 0; i < 10000; ++i) hirsel_core_add64((word)p, 1);
    return NULL;
}

int main(void) {
    assert(hirsel_core_mix(1,2,3,4,5,6,7) == 1234568 && observed == 1234567);
    assert(hirsel_core_pid() == (word)getpid());
    void *page = (void *)hirsel_core_page();
    assert(page != MAP_FAILED);
    char data[] = "abc";
    hirsel_core_copy((word)page, (word)data, sizeof data);
    assert(!strcmp(page, "abc") && !memcmp(data, "\0\0\0", sizeof data));
    assert(hirsel_core_sum((word)page, 3) == 294 && hirsel_core_sum(0, 0) == 0);
    assert(munmap(page, 4096) == 0);
    check8(); check16(); check32(); check64();
    word count = 0;
    pthread_t workers[4];
    for (int i = 0; i < 4; ++i) assert(!pthread_create(&workers[i], NULL, increment, &count));
    for (int i = 0; i < 4; ++i) assert(!pthread_join(workers[i], NULL));
    assert(count == 40000);
}
