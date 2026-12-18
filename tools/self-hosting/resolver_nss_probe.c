#define _GNU_SOURCE
#include <assert.h>
#include <netdb.h>
#include <nss.h>
#include <stdio.h>
#include <unistd.h>

extern int __real_getaddrinfo(const char *, const char *, const struct addrinfo *, struct addrinfo **);
extern void __real_freeaddrinfo(struct addrinfo *);

static struct addrinfo *owned;

static void oracle(const char *name) {
    const struct addrinfo hints = {.ai_family = AF_UNSPEC, .ai_socktype = SOCK_STREAM};
    struct addrinfo *head;
    assert(__real_getaddrinfo(name, NULL, &hints, &head) == 0);
    assert(head && (head->ai_family == AF_INET || head->ai_family == AF_INET6));
    dprintf(2, "oracle %s %d\n", name, head->ai_family);
    __real_freeaddrinfo(head);
}

int __wrap_getaddrinfo(const char *name, const char *service, const struct addrinfo *hints,
                       struct addrinfo **out) {
    static int configured;
    if (!configured) {
        assert(__nss_configure_lookup("hosts", "hirsellaw") == 0);
        configured = 1;
        oracle("DUP.TEST.");
        oracle("relative");
    }
    assert(!owned && !service && hints && !hints->ai_flags && !hints->ai_protocol);
    assert(hints->ai_family == AF_UNSPEC && hints->ai_socktype == SOCK_STREAM);
    dprintf(2, "lookup %s\n", name);
    int rc = __real_getaddrinfo(name, service, hints, out);
    if (!rc) owned = *out;
    else assert(rc == EAI_NONAME || rc == EAI_NODATA);
    return rc;
}

void __wrap_freeaddrinfo(struct addrinfo *head) {
    assert(head && head == owned);
    owned = NULL;
    __real_freeaddrinfo(head);
    assert(write(2, "free\n", 5) == 5);
}
