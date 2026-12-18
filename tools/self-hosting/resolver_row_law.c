#define _GNU_SOURCE
#include <netdb.h>

static struct addrinfo nodes[4];
static unsigned char v4[16] = {0, 0, 0, 0, 192, 0, 2, 17};
static unsigned char v6[28] = {[23] = 1};
static int busy;

int hs_getaddrinfo(const char *name, struct addrinfo **out) {
    if (busy || *out) __builtin_trap();
    if (!__builtin_memcmp(name, "Negative.", 10)) {
        *out = (struct addrinfo *)1;
        return -3;
    }
    int many = !__builtin_memcmp(name, "Distinct.", 10);
    if (!many && __builtin_memcmp(name, "Relative.", 10)) __builtin_trap();
    busy = 1;
    nodes[0] = (struct addrinfo){.ai_next = nodes + 1, .ai_family = AF_INET,
        .ai_addrlen = sizeof v4, .ai_addr = (struct sockaddr *)v4};
    nodes[1] = nodes[0];
    nodes[1].ai_next = nodes + 2;
    nodes[2] = (struct addrinfo){.ai_next = nodes + 3, .ai_family = AF_INET6,
        .ai_addrlen = sizeof v6, .ai_addr = (struct sockaddr *)v6};
    // A read past the final distinct row must fail, including after a managed fault.
    nodes[many ? 3 : 1] = (struct addrinfo){.ai_family = AF_INET, .ai_addrlen = sizeof v4,
        .ai_addr = (struct sockaddr *)1};
    *out = nodes;
    return 0;
}

void hs_freeaddrinfo(struct addrinfo *head) {
    if (!busy || head != nodes) __builtin_trap();
    busy = 0;
    __asm__ volatile ("syscall" :: "a"(1L), "D"(1L), "S"("free\n"), "d"(5L) : "memory", "rcx", "r11");
}
