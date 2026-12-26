#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
#include "refuse.h"

typedef uintptr_t Word;
typedef struct { char *data; Word len, cap; } Buffer;
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Outcome outcome; Word inode; } StatOutcome;
typedef uint8_t (*Entry)(Word, Word, Word);
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Word hirsel_core_entry_grant(Word, uint8_t, Word);
extern Outcome hirsel_core_host_op(Word, uint8_t, Word, Buffer *, uint8_t, Word);
extern Outcome hirsel_core_host_dir_entry(Word, uint8_t, Word, Buffer *, Buffer *, Word);
extern StatOutcome hirsel_core_host_stat(Word, uint8_t, Word, Buffer *, uint8_t, Word);

static void put(const char *path, uint32_t value) {
    int fd = open(path, O_WRONLY | O_CREAT | O_EXCL, 0600);
    assert(fd >= 0 && write(fd, &value, sizeof value) == sizeof value && !close(fd));
}

static void check_read(Word ctx, Word dir, char *path, uint32_t expected) {
    Buffer name = {path, strlen(path), 0};
    Outcome file = hirsel_core_host_op(ctx, 0, dir, &name, 0, 0);
    assert(!file.error && !file.status && file.value);
    char bytes[sizeof expected + 1];
    Buffer data = {bytes, 0, sizeof bytes};
    Outcome got = hirsel_core_host_op(ctx, 1, file.value, &data, 0, 0);
    assert(!got.error && !got.status && got.value == sizeof expected);
    assert(data.len == sizeof expected && !memcmp(bytes, &expected, sizeof expected));
    Outcome closed = hirsel_core_host_op(ctx, 3, file.value, NULL, 0, 0);
    assert(!closed.error && !closed.status);
}

static uint8_t laws(Word ctx, Word cfg, Word out) {
    (void)out;
    Word dir = hirsel_core_entry_grant(cfg, 0, 0);
    check_read(ctx, dir, "one", 1);
    check_read(ctx, dir, "a/two", 2);
    check_read(ctx, dir, "a/b/c/four", 4);
    check_read(ctx, dir, "a/inside/b/c/four", 4);
#define PATH(s) {s, sizeof(s) - 1, 0}
    Buffer denied[] = {
        PATH("a/outside/file"), PATH("absolute/one"), PATH("a/b/c/link"),
        PATH("../file"), PATH("a/../one"), PATH("a/b"), PATH("a/pipe"), PATH("one/file"),
        PATH(""), PATH("/one"), PATH("a/"), PATH("a//two"), PATH("a/./two"), PATH("a/two\0x"),
    };
    Buffer missing[] = {PATH("a/missing"), PATH("absent/file")};
#undef PATH
    for (size_t i = 0; i < sizeof denied / sizeof *denied; ++i)
        assert(hirsel_core_host_op(ctx, 0, dir, &denied[i], 0, 0).error == 2);
    for (size_t i = 0; i < sizeof missing / sizeof *missing; ++i)
        assert(hirsel_core_host_op(ctx, 0, dir, &missing[i], 0, 0).error == 1);
    Buffer name = {"a/two", 5, 0};
    for (unsigned strict = 0; strict < 2; ++strict) {
        Outcome file = strict ? hirsel_core_host_dir_entry(ctx, 81, dir, &name, NULL, 0)
                              : hirsel_core_host_op(ctx, 0, dir, &name, 0, 0);
        assert(!file.error && !file.status && file.value);
        Word size = strict ? 2 : 7;
        assert(!truncate(name.data, size));
        Outcome stat = hirsel_core_host_stat(ctx, 47, file.value, NULL, 0, 0).outcome;
        assert(!stat.error && !stat.status && stat.value == size);
        assert(!hirsel_core_host_op(ctx, 3, file.value, NULL, 0, 0).error);
    }
    return 0;
}

static uint8_t confined_only(Word ctx, Word cfg, Word out) {
    (void)out;
    Word dir = hirsel_core_entry_grant(cfg, 0, 0);
    refuse(SYS_openat, EPERM);
    check_read(ctx, dir, "a/two", 2);
    check_read(ctx, dir, "a/inside/b/c/four", 4);
    return 0;
}

static uint8_t without_openat2(Word ctx, Word cfg, Word out) {
    (void)out;
    Word dir = hirsel_core_entry_grant(cfg, 0, 0);
    refuse(SYS_openat2, ENOSYS);
    check_read(ctx, dir, "one", 1);
    Buffer nested = {"a/two", 5, 0};
    assert(hirsel_core_host_op(ctx, 0, dir, &nested, 0, 0).error == ((Word)ENOSYS << 32 | 5));
    return 0;
}

static void isolated(Word *input, Entry body) {
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) _exit(hirsel_core_os_run(input, 0, body));
    int status;
    assert(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && !WEXITSTATUS(status));
}

static char paths[1000][16];

static uint8_t measure(Word ctx, Word cfg, Word out) {
    (void)out;
    Word dir = hirsel_core_entry_grant(cfg, 0, 0);
    struct timespec start, end;
    puts("begin nested reads");
    fflush(stdout);
    assert(!clock_gettime(CLOCK_MONOTONIC, &start));
    for (unsigned i = 0; i < 1000; ++i) check_read(ctx, dir, paths[i], i);
    assert(!clock_gettime(CLOCK_MONOTONIC, &end));
    printf("elapsed_ns %ld\n", (end.tv_sec - start.tv_sec) * 1000000000L + end.tv_nsec - start.tv_nsec);
    fflush(stdout);
    return 0;
}

int main(int argc, char **argv) {
    assert(argc == 1 || (argc == 2 && !strcmp(argv[1], "--measure")));
    char tmp[] = "nested-open-XXXXXX";
    assert(mkdtemp(tmp) && !chdir(tmp) && !mkdir("root", 0700) && !chdir("root"));
    assert(!mkdir("a", 0700) && !mkdir("a/b", 0700) && !mkdir("a/b/c", 0700));
    Word params[] = {0, 0}, root[] = {(Word)"\0ro:.", 5};
    Word input[40] = {1048576, [3] = (Word)root, [4] = 1, [7] = (Word)params, [8] = 1};
    if (argc == 2) {
        for (unsigned i = 0; i < 1000; ++i) {
            assert(snprintf(paths[i], sizeof paths[i], "a/b/c/%03u", i) == 9);
            put(paths[i], i);
        }
        assert(!hirsel_core_os_run(input, 0, measure));
        for (unsigned i = 0; i < 1000; ++i) assert(!unlink(paths[i]));
    } else {
        put("one", 1);
        put("a/two", 2);
        put("a/b/c/four", 4);
        put("../file", 5);
        char *absolute = getcwd(NULL, 0);
        assert(absolute && !symlink(absolute, "absolute"));
        free(absolute);
        assert(!symlink("../a", "a/inside") && !symlink("../..", "a/outside"));
        assert(!symlink("four", "a/b/c/link") && !mkfifo("a/pipe", 0600));
        isolated(input, confined_only);
        isolated(input, without_openat2);
        assert(!hirsel_core_os_run(input, 0, laws));
        assert(!unlink("a/pipe") && !unlink("a/b/c/link") && !unlink("a/outside"));
        assert(!unlink("a/inside") && !unlink("absolute") && !unlink("../file"));
        assert(!unlink("a/b/c/four") && !unlink("a/two") && !unlink("one"));
        puts("Direct nested reads, confinement, file kinds and syscall selection passed");
    }
    assert(!rmdir("a/b/c") && !rmdir("a/b") && !rmdir("a"));
    assert(!chdir("..") && !rmdir("root") && !chdir("..") && !rmdir(tmp));
}
