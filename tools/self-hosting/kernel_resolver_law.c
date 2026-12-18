// Link the launcher object and resolver.c with --wrap=getaddrinfo and
// --wrap=freeaddrinfo. No network service or resolver configuration is used.
#define _GNU_SOURCE
#include <assert.h>
#include <netdb.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#ifdef NDEBUG
#error resolver law requires assertions
#endif

struct issuer {
    int stop, rows, pending;
};

extern int hirsel_kernel_resolve_launcher(const char *, size_t, struct issuer *);

static struct addrinfo nodes[8];
static struct sockaddr_in v4;
static struct sockaddr_in6 v6;
static struct issuer state;
static int lookups, releases, status, empty;
static const char *spelling;

int __wrap_getaddrinfo(const char *name, const char *service, const struct addrinfo *hints,
                       struct addrinfo **out) {
    assert(!lookups && !releases && !state.rows);
    ++lookups;
    assert(!strcmp(spelling, name) && !service && !*out);
    assert(!hints->ai_flags && !hints->ai_protocol && hints->ai_family == AF_UNSPEC);
    assert(hints->ai_socktype == SOCK_STREAM);
    if (status) {
        *out = (struct addrinfo *)(uintptr_t)1;
        return status;
    }
    *out = empty ? NULL : nodes;
    return 0;
}

void __wrap_freeaddrinfo(struct addrinfo *head) {
    assert(!status && !empty && lookups == 1 && !releases && head == nodes);
    ++releases;
}

int hirsel_resolver_row_launcher(struct issuer *s, int family, const void *bytes, size_t count) {
    assert(s == &state && lookups == 1 && !releases && !s->pending);
    assert(s->rows < 3);
    if (s->rows == 1) {
        assert(family == AF_INET6 && bytes == &v6 && count == sizeof v6);
    } else {
        assert(family == AF_INET && bytes == &v4 && count == sizeof v4);
    }
    ++s->rows;
    if (s->stop < 0) {
        s->pending = s->stop;
        return 0;
    }
    return s->rows < s->stop;
}

static void check(int code, int null_head, int stop, int rows) {
    state = (struct issuer){.stop = stop};
    status = code;
    empty = null_head;
    lookups = releases = 0;
    assert(hirsel_kernel_resolve_launcher(spelling, strlen(spelling), &state) == code);
    assert(lookups == 1 && releases == (!code && !null_head));
    assert(state.rows == rows && state.pending == (stop < 0 ? stop : 0));
}

int main(void) {
    const char name[] = "DuP.Test.";
    assert(hirsel_kernel_resolve_launcher(name, 0, &state) == EAI_FAIL);
    assert(hirsel_kernel_resolve_launcher(name, SIZE_MAX, &state) == EAI_FAIL);
    assert(hirsel_kernel_resolve_launcher(name, 255, &state) == EAI_FAIL);
    assert(hirsel_kernel_resolve_launcher("a\0b", 3, &state) == EAI_FAIL);
    assert(hirsel_kernel_resolve_launcher(NULL, 1, &state) == EAI_FAIL);
    assert(hirsel_kernel_resolve_launcher(name, 1, NULL) == EAI_FAIL);
    assert(!lookups && !releases);
    for (unsigned i = 0; i < 8; ++i) {
        nodes[i].ai_next = i == 7 ? NULL : &nodes[i + 1];
        nodes[i].ai_family = AF_INET;
        nodes[i].ai_addrlen = sizeof v4;
        nodes[i].ai_addr = (struct sockaddr *)&v4;
        nodes[i].ai_canonname = (char *)(uintptr_t)1;
    }
    nodes[0].ai_family = AF_UNIX;
    nodes[1].ai_addrlen--;
    nodes[2].ai_addr = NULL;
    nodes[4].ai_family = AF_INET6;
    nodes[4].ai_addrlen = 0x1001c;
    nodes[5].ai_family = AF_INET6;
    nodes[5].ai_addrlen = sizeof v6;
    nodes[5].ai_addr = (struct sockaddr *)&v6;
    nodes[6].ai_addrlen++;
    spelling = name;
    check(EAI_NONAME, 0, 3, 0);
    check(EAI_NODATA, 0, 3, 0);
    check(EAI_AGAIN, 0, 3, 0);
    check(1234, 0, 3, 0);
    check(0, 1, 3, 0);
    check(0, 0, 0, 1);
    check(0, 0, 2, 2);
    check(0, 0, -1, 1);
    check(0, 0, -2, 1);
    check(0, 0, 4, 3);
    char longest[255];
    memset(longest, 'A', 254);
    longest[63] = longest[127] = longest[191] = longest[253] = '.';
    longest[254] = 0;
    spelling = longest;
    check(0, 0, 4, 3);
    puts("resolver spelling, signed errors, borrowed rows and single release passed");
}
