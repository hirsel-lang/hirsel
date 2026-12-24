#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

extern void *hirsel_core_context_new(uint64_t);
extern void hirsel_core_context_free(void *);
extern void *hirsel_core_foreign_resolve(void *, const char *, const char *, const char *);

static void refused(void *ctx, const char *library, const char *version) {
    static const char expected[] = "run stop: ForeignLibrary\n";
    char text[64] = {0};
    int ends[2], status;
    assert(pipe(ends) == 0);
    pid_t child = fork();
    assert(child >= 0);
    if (child == 0) {
        if (dup2(ends[1], 2) != 2) _exit(1);
        hirsel_core_foreign_resolve(ctx, library, "strlen", version);
        _exit(0);
    }
    close(ends[1]);
    size_t n = 0;
    ssize_t got;
    while (n < sizeof text - 1 && (got = read(ends[0], text + n, sizeof text - 1 - n)) > 0) n += (size_t)got;
    close(ends[0]);
    assert(waitpid(child, &status, 0) == child);
    assert(WIFEXITED(status) && WEXITSTATUS(status) == 102 && strcmp(text, expected) == 0);
}

int main(void) {
    void *ctx = hirsel_core_context_new(1 << 20);
    assert(ctx);
    size_t (*length)(const char *) = hirsel_core_foreign_resolve(ctx, NULL, "strlen", NULL);
    assert(length && length("hello") == 5);
    assert(!hirsel_core_foreign_resolve(ctx, NULL, "hirsel_missing_symbol", NULL));
    refused(ctx, "libc.so.6", NULL);
    refused(ctx, NULL, "GLIBC_2.17");
    hirsel_core_context_free(ctx);
    puts("Foreign default and missing symbol lookups passed, and a named library or version was refused");
    return 0;
}
