#define _GNU_SOURCE
#include <dlfcn.h>
#include <fcntl.h>
#include <link.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

// The library that the `folders` checks install, and a helper that prints every library the
// loader mapped for it, then each argument that it can still load or open, or open to write.
#ifdef LIBRARY
int held(void) { return getpid(); }
#else
int held(void);

static int show(struct dl_phdr_info *info, size_t n, void *none) {
    (void)n; (void)none;
    if (*info->dlpi_name && strncmp(info->dlpi_name, "linux-vdso", 10)) puts(info->dlpi_name);
    return 0;
}

int main(int argc, char **argv) {
    if (held() != getpid()) return 98;
    dl_iterate_phdr(show, NULL);
    for (int i = 1; i < argc; ++i) {
        if (dlopen(argv[i], RTLD_NOW) || open(argv[i], O_RDONLY) >= 0) printf("reached %s\n", argv[i]);
        if (open(argv[i], O_WRONLY) >= 0) printf("writes %s\n", argv[i]);
    }
    return 0;
}
#endif
