#define _GNU_SOURCE
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

int main(int argc, char **argv) {
    if (argc == 2 && strcmp(argv[1], "--version") == 0) {
        puts("hirsel " VERSION);
        return 0;
    }
    if (argc == 3 && !strcmp(argv[1], "env") && !strcmp(argv[2], "--json")) {
        char exe[PATH_MAX], cwd[PATH_MAX];
        if (!realpath("/proc/self/exe", exe) || !getcwd(cwd, sizeof(cwd)) ||
            strcmp(getenv("HOME"), cwd) || strcmp(getenv("TMPDIR"), cwd)) return 2;
        *strrchr(exe, '/') = 0;
        printf("{\"v\":2,\"result\":{\"version\":\"" VERSION "\",\"target\":\"x86_64-unknown-linux-gnu\","
               "\"installed_root\":\"%s\",\"products\":{\"core\":{\"registered\":true},"
               "\"std\":{\"registered\":true}}}}\n", exe);
        return 0;
    }
    if (argc != 2) return 1;
    puts(argv[1]);
    return 0;
}
