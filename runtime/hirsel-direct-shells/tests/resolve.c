#include <assert.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

extern void hirsel_core_foreign_resolve(void *, const void *, uint64_t);

static struct {
    size_t (*length)(const char *);
    void *left_out;
    char strlen_name[8], missing[24], libc[16];
} image = {NULL, &image, "strlen", "hirsel_missing_symbol", "libc.so.6"};

#define AT(field) ((uint32_t)((char *)&image.field - (char *)&image))

static void refused(void) {
    static const char expected[] = "not started: libc.so.6 has no symbol hirsel_missing_symbol\n";
    const uint32_t rows[][3] = {{AT(strlen_name), AT(libc), AT(length)}, {AT(missing), AT(libc), AT(left_out)}};
    char text[128] = {0};
    int ends[2], status;
    assert(pipe(ends) == 0);
    pid_t child = fork();
    assert(child >= 0);
    if (child == 0) {
        if (dup2(ends[1], 2) != 2) _exit(1);
        hirsel_core_foreign_resolve(&image, rows, 2);
        _exit(0);
    }
    close(ends[1]);
    size_t n = 0;
    ssize_t got;
    while (n < sizeof text - 1 && (got = read(ends[0], text + n, sizeof text - 1 - n)) > 0) n += (size_t)got;
    close(ends[0]);
    assert(waitpid(child, &status, 0) == child);
    assert(WIFEXITED(status) && WEXITSTATUS(status) == 103 && strcmp(text, expected) == 0);
}

int main(void) {
    const uint32_t rows[][3] = {{AT(missing), 0, AT(left_out)}, {AT(strlen_name), AT(libc), AT(length)}};
    hirsel_core_foreign_resolve(&image, rows, 2);
    assert(image.length && image.length("hello") == 5);
    assert(!image.left_out);
    refused();
    puts("Foreign imports were found, one of a library left out stayed null, and a missing one was refused by name");
    return 0;
}
