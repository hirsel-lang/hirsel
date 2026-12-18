/* Private Linux x86-64 Direct law. In bash from the repository root:
   tmp=$(mktemp -d)
   python3 -B -m tools.compiler_cycle.git_inspector "$tmp/inspect.o" --probe "$tmp/caller.o"
   cc -Wl,--wrap=checker_stat tools/tests/git-inspector{.c,-probe.s} "$tmp/"{inspect,caller}.o \
      tools/self-hosting/{git-direct,git-credential,checker-stat,checker-files}-x86_64.s -o "$tmp/law"
   (cd "$tmp" && ./law </dev/null)
*/
#define _GNU_SOURCE
#undef NDEBUG
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdlib.h>
#include <sys/stat.h>
#include <unistd.h>

#define READ (1UL << 32)
struct name { const char *data; long len; };
struct scoped { uint64_t lifted; const void *environment; };
struct result { uint64_t tag, first, second; };
extern const unsigned char git_direct_live, git_direct_record, git_direct_replay;
extern long generation_open(long, const struct name *);
extern long probe_git_inspect(struct result *, uint64_t *, const struct scoped *);
extern long __real_checker_stat(int, uint64_t *);

static unsigned calls;
static int other_owner, broken;

long __wrap_checker_stat(int fd, uint64_t *facts) {
    ++calls;
    if (broken) return -EIO;
    long rc = __real_checker_stat(fd, facts);
    if (!rc && other_owner) facts[4] ^= 0x80000000u;
    return rc;
}

static void check(uint64_t file, const void *env, unsigned issues,
                  unsigned tag, unsigned first, unsigned second) {
    const struct scoped inspect = {2, env};
    struct result out = {UINT64_MAX, UINT64_MAX, UINT64_MAX};
    uint64_t slot = file;
    calls = 0;
    assert(!probe_git_inspect(&out, &slot, &inspect));
    assert(calls == issues && slot == file);
    assert(out.tag == tag && out.first == first && out.second == second);
}

int main(void) {
    char scratch[] = "inspector.XXXXXX";
    assert(mkdtemp(scratch) && !chdir(scratch));
    int dir = open(".", O_RDONLY | O_DIRECTORY | O_CLOEXEC);
    int made = open("held", O_CREAT | O_EXCL | O_WRONLY, 0600);
    assert(dir > 0 && made > 0 && !fchmod(made, 0600) && !close(made));
    const struct name leaf = {"held", 4};
    assert(!close(0));
    long held = generation_open(READ | dir, &leaf);
    assert(held == READ && !unlink("held"));
    const void *live = &git_direct_live;
    unsigned char copy = git_direct_live;
    check(held, NULL, 0, 1, 1, 0);
    check(held, &copy, 0, 1, 1, 0);
    check(held, (const void *)1, 0, 1, 1, 0);
    check(held, &git_direct_record, 0, 1, 1, 0);
    check(held, &git_direct_replay, 0, 1, 1, 0);
    check(0, live, 0, 1, 1, 0);
    check(2 * READ, live, 0, 1, 1, 0);
    check(3 * READ, live, 0, 1, 1, 0);
    check(READ | dir, live, 1, 1, 1, 0);
    check(held, live, 1, 0, 1, 0600);
    assert(!fchmod(0, 0644));
    check(held, live, 1, 0, 1, 0644);
    other_owner = 1;
    check(held, live, 1, 0, 0, 0644);
    broken = 1;
    check(held, live, 1, 1, 4, EIO);
    broken = 0;
    assert(fcntl(0, F_GETFD) == FD_CLOEXEC && lseek(0, 0, SEEK_CUR) == 0);
    assert(!close(0));
    check(held, live, 1, 1, 3, 0);
    assert(!close(dir) && !chdir("..") && !rmdir(scratch));
    return 0;
}
