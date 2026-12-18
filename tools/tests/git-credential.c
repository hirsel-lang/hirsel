/* Linux x86-64. From the repository root in bash:
   tmp=$(mktemp -d)
   cc -Wl,--wrap=checker_stat tools/tests/git-credential.c \
      tools/self-hosting/{git-credential,checker-files,checker-stat}-x86_64.s -o "$tmp/law"
   (cd "$tmp" && ./law </dev/null)
*/
#define _GNU_SOURCE
#undef NDEBUG
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/stat.h>
#include <unistd.h>

#define READ (1UL << 32)
enum { UNAVAILABLE, LIVE, RECORD, REPLAY };
struct bytes { const char *data; long len; };
struct metadata { uint64_t owned_by_caller, mode; };
extern long generation_open(long, const struct bytes *);
extern long git_credential_metadata(uint64_t, struct metadata *, uint64_t);
extern long __real_checker_stat(int, uint64_t *);

static unsigned calls;
static int other_owner;

long __wrap_checker_stat(int fd, uint64_t *facts) {
    ++calls;
    long rc = __real_checker_stat(fd, facts);
    if (!rc && other_owner) {
        facts[4] ^= 0x80000000u;
    }
    return rc;
}

static void refused(uint64_t file, uint64_t run, long error, unsigned issues) {
    struct metadata out = {UINT64_MAX, UINT64_MAX};
    calls = 0;
    assert(git_credential_metadata(file, &out, run) == error);
    assert(calls == issues);
    assert(out.owned_by_caller == UINT64_MAX && out.mode == UINT64_MAX);
}

static void inspect(uint64_t file, unsigned mode, unsigned owner) {
    struct metadata out = {UINT64_MAX, UINT64_MAX};
    calls = 0;
    assert(!git_credential_metadata(file, &out, LIVE));
    assert(calls == 1 && out.owned_by_caller == owner && out.mode == mode);
    assert(fcntl((int)file, F_GETFD) == FD_CLOEXEC);
    assert(lseek((int)file, 0, SEEK_CUR) == 0);
}

int main(void) {
    char scratch[] = "metadata.XXXXXX";
    assert(mkdtemp(scratch) && !chdir(scratch));
    int root = open(".", O_RDONLY | O_DIRECTORY | O_CLOEXEC);
    assert(root > 0);
    int made = open("held", O_CREAT | O_EXCL | O_WRONLY, 0600);
    assert(made > 0 && !fchmod(made, 0600) && !close(made));
    // Exercise the real no-follow regular-file open, including descriptor zero.
    assert(!close(0));
    const struct bytes name = {"held", 4};
    long held = generation_open(READ | root, &name);
    assert(held == READ);
    inspect(held, 0600, 1);
    refused(held, RECORD, -EACCES, 0);
    refused(held, REPLAY, -EACCES, 0);
    refused(held, UNAVAILABLE, -EACCES, 0);
    refused(held, READ | LIVE, -EACCES, 0);
    refused(0, LIVE, -EACCES, 0);
    refused(2 * READ, LIVE, -EACCES, 0);
    refused(3 * READ, LIVE, -EACCES, 0);
    refused(READ | root, LIVE, -EACCES, 1);

    assert(!rename("held", "original"));
    made = open("held", O_CREAT | O_EXCL | O_WRONLY, 0600);
    assert(made > 0 && !fchmod(made, 0644) && !close(made));
    long replacement = generation_open(READ | root, &name);
    assert(replacement > (long)READ);
    inspect(replacement, 0644, 1);
    inspect(held, 0600, 1);
    other_owner = 1;
    inspect(held, 0600, 0);
    other_owner = 0;
    for (unsigned bit = 1; bit <= 04000; bit <<= 1) {
        assert(!fchmod((int)held, bit));
        inspect(held, bit, 1);
    }
    assert(!fchmod((int)held, 07777));
    inspect(held, 07777, 1);
    assert(!close((int)held));
    refused(held, LIVE, -EBADF, 1);
    inspect(replacement, 0644, 1);
    assert(!close((int)replacement));
    assert(!close(root) && !unlink("original") && !unlink("held"));
    assert(!chdir("..") && !rmdir(scratch));
    return 0;
}
