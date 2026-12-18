#define _GNU_SOURCE
#include <netdb.h>
#include <stddef.h>

#if defined(__APPLE__) && defined(__aarch64__)
#if !__is_target_os(macos) && !__is_target_os(ios)
#error unsupported Apple resolver target
#endif
#define ADDRESS_OFFSET 32
_Static_assert(AF_INET6 == 30 && EAI_NONAME == 8 && EAI_NODATA == 7, "Apple resolver ABI");
#elif defined(__linux__) && defined(__GLIBC__) && (defined(__x86_64__) || defined(__aarch64__))
#define ADDRESS_OFFSET 24
_Static_assert(AF_INET6 == 10 && EAI_NONAME == -2 && EAI_NODATA == -5, "Linux resolver ABI");
#else
#error unsupported resolver target
#endif

// The checked walker borrows only these fields until the original head is freed.
_Static_assert(sizeof(struct addrinfo) == 48 && _Alignof(struct addrinfo) == 8 &&
               offsetof(struct addrinfo, ai_family) == 4 &&
               offsetof(struct addrinfo, ai_addrlen) == 16 &&
               offsetof(struct addrinfo, ai_addr) == ADDRESS_OFFSET &&
               offsetof(struct addrinfo, ai_next) == 40, "addrinfo layout");
_Static_assert(AF_INET == 2 && sizeof(struct sockaddr_in) == 16 &&
               offsetof(struct sockaddr_in, sin_addr) == 4 &&
               sizeof(struct sockaddr_in6) == 28 &&
               offsetof(struct sockaddr_in6, sin6_addr) == 8, "address layout");

int hs_getaddrinfo(const char *name, struct addrinfo **out) {
    static const struct addrinfo hints = {.ai_family = AF_UNSPEC, .ai_socktype = SOCK_STREAM};
    return getaddrinfo(name, NULL, &hints, out);
}

void hs_freeaddrinfo(struct addrinfo *head) {
    freeaddrinfo(head);
}
