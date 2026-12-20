#include <assert.h>
#include <dlfcn.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

extern void *hirsel_core_context_new(uint64_t);
extern void hirsel_core_context_free(void *);
extern void *hirsel_core_foreign_resolve(void *, const char *, const char *, const char *);
extern void *__real_dlopen(const char *, int);

static unsigned opens;
void *__wrap_dlopen(const char *path, int flags) {
    assert(flags == (RTLD_NOW | RTLD_LOCAL));
    opens++;
    return __real_dlopen(path, flags);
}

int main(void) {
#if defined(__aarch64__)
    const char *version = "GLIBC_2.17";
#else
    const char *version = "GLIBC_2.2.5";
#endif
    void *ctx = hirsel_core_context_new(1 << 20);
    assert(ctx);
    char library[] = "libc.so.6";
    assert(!hirsel_core_foreign_resolve(ctx, library, NULL, NULL));
    size_t (*length)(const char *) = hirsel_core_foreign_resolve(ctx, NULL, "strlen", NULL);
    assert(length && length("hello") == 5 && opens == 0);
    void *symbol = hirsel_core_foreign_resolve(ctx, library, "strlen", version);
    assert(symbol && ((size_t (*)(const char *))symbol)("abc") == 3 && opens == 1);
    memset(library, 0, sizeof library);
    assert(hirsel_core_foreign_resolve(ctx, "libc.so.6", "strlen", version) == symbol);
    assert(hirsel_core_foreign_resolve(ctx, "libc.so.6", "strcmp", NULL));
    assert(!hirsel_core_foreign_resolve(ctx, "libc.so.6", "strlen", "GLIBC_missing"));
    assert(!hirsel_core_foreign_resolve(ctx, NULL, "hirsel_missing_symbol", NULL));
    assert(opens == 1);
    assert(!hirsel_core_foreign_resolve(ctx, "/dev/null", "strlen", NULL));
    assert(opens == 2);
    hirsel_core_context_free(ctx);
    puts("Foreign default, named, cached, versioned and missing symbol lookups passed");
    return 0;
}
