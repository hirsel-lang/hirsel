// Fixed compiler outputs embedded by prepared_run_laws.py. No input channel.
#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

typedef uintptr_t Word;
typedef struct { const void *data; Word len, cap; } List;
typedef struct { Word tag, fd, dev, ino; } Held;
typedef struct { Word tag, proc, detail; } Child;
typedef struct { Word tag, proc, out, err; } TestChild;
extern void prepared_seal_run(const List **, Held *);
extern void prepared_open_fixture(const List *, Held *);
extern void prepared_issue_run(const Word *, Child *);
extern void prepared_issue_test_fixture(const Word *, TestChild *);
extern void probe_wait(const Word *, Word *);
extern void probe_drop(Word);
#define FIXTURE(name) extern const unsigned char _binary_##name##_start[], _binary_##name##_end[]
FIXTURE(member);
FIXTURE(holding);
FIXTURE(passing);
FIXTURE(failing);
#define SEAL(name) seal(_binary_##name##_start, _binary_##name##_end)

static Held seal(const unsigned char *start, const unsigned char *end) {
    List bytes = {start, end - start, 0};
    const List *slot = &bytes;
    Held out = {0};
    prepared_seal_run(&slot, &out);
    assert(out.tag == 0 && out.fd >= 3);
    assert(fcntl(out.fd, F_GETFD) == FD_CLOEXEC);
    assert(pwrite(out.fd, "!", 1, 0) < 0 && errno == EPERM);
    assert(ftruncate(out.fd, 0) < 0 && errno == EPERM);
    return out;
}

static Child issue(Held h, int dir) {
    List name = {"app", 4, 0};
    const List *item = &name;
    List argv = {&item, 1, 0};
    Word request[] = {h.fd, h.dev, h.ino, dir, (Word)&argv};
    Child child = {0};
    prepared_issue_run(request, &child);
    return child;
}

static int execute(Held h, int dir, int expected) {
    Child child = issue(h, dir);
    if (child.tag) fprintf(stderr, "launch error %lu (%lu)\n", child.proc, child.detail);
    assert(child.tag == 0);
    assert(fcntl(h.fd, F_GETFD) < 0 && errno == EBADF);
    Child replay = issue(h, dir);
    assert(replay.tag == 1 && replay.proc == 0);
    Word wait[] = {child.proc, 0, 0, 0}, result[3] = {0};
    probe_wait(wait, result);
    assert(result[0] == 0 && result[1] == 0 && result[2] == (Word)expected);
    probe_drop(child.proc);
    assert(waitpid(-1, NULL, WNOHANG) == -1 && errno == ECHILD);
    return result[2];
}

static void cancel(int dir) {
    // The launcher has an open descriptor without CLOEXEC. The child must lose it.
    int spare = fcntl(dir, F_DUPFD, 55);
    assert(spare >= 55);
    Child child = issue(SEAL(holding), dir);
    assert(child.tag == 0);
    int pid = (int)child.proc, pidfd = child.proc >> 32;
    assert(waitpid(pid, NULL, WNOHANG) == 0);
    char path[80];
    snprintf(path, sizeof(path), "/proc/%d/fd/%d", pid, spare);
    struct stat st;
    assert(lstat(path, &st) == -1 && errno == ENOENT);
    assert(fcntl(pidfd, F_GETFD) >= 0);
    probe_drop(child.proc);
    assert(fcntl(pidfd, F_GETFD) < 0 && errno == EBADF);
    assert(waitpid(-1, NULL, WNOHANG) == -1 && errno == ECHILD);
    close(spare);
}

static Held open_fx(const char *path, size_t len) {
    List raw = {path, len, 0};
    Held out = {0};
    prepared_open_fixture(&raw, &out);
    return out;
}

static void check_fixtures(int dir) {
    assert(mkdir("fx_a", 0700) == 0);
    assert(mkdir("fx_a/sub", 0700) == 0);
    assert(mkdir("fx_b", 0700) == 0);
    int f = open("fx_file", O_CREAT | O_WRONLY | O_CLOEXEC, 0600);
    assert(f >= 3);
    close(f);
    assert(symlink("fx_a/sub", "fx_leaf_link") == 0);
    assert(symlink("fx_a", "fx_mid_link") == 0);

    // Valid relative and absolute opens succeed with O_PATH | O_CLOEXEC and matching dev/ino.
    struct stat want_st = {0};
    assert(stat("fx_a/sub", &want_st) == 0);
    Held fx = open_fx("fx_a/sub", 8);
    assert(fx.tag == 0 && fx.fd >= 3 && fx.dev == (Word)want_st.st_dev && fx.ino == (Word)want_st.st_ino);
    assert(fcntl(fx.fd, F_GETFD) == FD_CLOEXEC);
    assert((fcntl(fx.fd, F_GETFL) & O_PATH) != 0);

    char cwd[2048], abs_path[2200];
    assert(getcwd(cwd, sizeof(cwd)) != NULL);
    int abs_len = snprintf(abs_path, sizeof(abs_path), "%s/fx_a/sub", cwd);
    assert(abs_len > 0);
    Held abs_fx = open_fx(abs_path, (size_t)abs_len);
    assert(abs_fx.tag == 0 && abs_fx.fd >= 3 && abs_fx.dev == fx.dev && abs_fx.ino == fx.ino);
    close(abs_fx.fd);

    // Missing, file, leaf symlink, intermediate symlink, magic link, empty, NUL all refused.
    Held miss = open_fx("fx_missing", 10);
    assert(miss.tag == 1 && miss.fd == 0);
    Held reg = open_fx("fx_file", 7);
    assert(reg.tag == 1 && reg.fd == 1);
    Held leaf = open_fx("fx_leaf_link", 12);
    assert(leaf.tag == 1 && leaf.fd == 1);
    Held mid = open_fx("fx_mid_link/sub", 15);
    assert(mid.tag == 1 && mid.fd == 1);
    char magic[64];
    int mlen = snprintf(magic, sizeof(magic), "/proc/self/fd/%lu", (unsigned long)fx.fd);
    Held mres = open_fx(magic, (size_t)mlen);
    assert(mres.tag == 1 && mres.fd == 1);
    Held empty = open_fx("", 0);
    assert(empty.tag == 1 && empty.fd == 1);
    Held nul = open_fx("fx_a\0sub", 8);
    assert(nul.tag == 1 && nul.fd == 1);

    // Valid fixture fd handoff delivers ONLY fd 8 (plus 0,1,2) and survives path rename/swap.
    int spare = fcntl(dir, F_DUPFD, 55);
    assert(spare >= 55);
    assert(rename("fx_a/sub", "fx_a/sub_moved") == 0);
    List name = {"app", 4, 0};
    const List *item = &name;
    List argv = {&item, 1, 0};
    Held held_img = SEAL(holding);
    Word req[] = {held_img.fd, held_img.dev, held_img.ino, (Word)dir, (Word)&argv, fx.fd, fx.dev, fx.ino};
    TestChild tc = {0};
    prepared_issue_test_fixture(req, &tc);
    assert(tc.tag == 0 && tc.out != 0 && tc.err != 0);
    int pid = (int)tc.proc;
    assert(waitpid(pid, NULL, WNOHANG) == 0);
    char fd8_path[80], spare_path[80];
    snprintf(fd8_path, sizeof(fd8_path), "/proc/%d/fd/8", pid);
    snprintf(spare_path, sizeof(spare_path), "/proc/%d/fd/%d", pid, spare);
    struct stat st8 = {0}, st_spare = {0};
    assert(stat(fd8_path, &st8) == 0 && st8.st_dev == want_st.st_dev && st8.st_ino == want_st.st_ino);
    assert(lstat(spare_path, &st_spare) == -1 && errno == ENOENT);
    probe_drop(tc.proc);
    close((int)tc.out);
    close((int)tc.err);
    assert(fcntl(fx.fd, F_GETFD) == FD_CLOEXEC);

    // Collision case: fixture already lives on fd 8 in parent -> child still gets fd 8.
    int saved8 = fcntl(8, F_DUPFD_CLOEXEC, 30);
    assert(dup3(fx.fd, 8, O_CLOEXEC) == 8);
    Held held_img8 = SEAL(holding);
    Word req8[] = {held_img8.fd, held_img8.dev, held_img8.ino, (Word)dir, (Word)&argv, 8, fx.dev, fx.ino};
    TestChild tc8 = {0};
    prepared_issue_test_fixture(req8, &tc8);
    assert(tc8.tag == 0);
    int pid8 = (int)tc8.proc;
    snprintf(fd8_path, sizeof(fd8_path), "/proc/%d/fd/8", pid8);
    assert(stat(fd8_path, &st8) == 0 && st8.st_dev == want_st.st_dev && st8.st_ino == want_st.st_ino);
    probe_drop(tc8.proc);
    close((int)tc8.out);
    close((int)tc8.err);
    if (saved8 >= 0) {
        assert(dup3(saved8, 8, O_CLOEXEC) == 8);
        close(saved8);
    } else {
        close(8);
    }

    // Swapped fixture fd (different directory inode) is refused before spawn.
    Held fx_b = open_fx("fx_b", 4);
    assert(fx_b.tag == 0 && fx_b.ino != fx.ino);
    Held held_swap = SEAL(holding);
    Word req_swap[] = {held_swap.fd, held_swap.dev, held_swap.ino, (Word)dir, (Word)&argv, fx_b.fd, fx.dev, fx.ino};
    TestChild tc_swap = {0};
    prepared_issue_test_fixture(req_swap, &tc_swap);
    assert(tc_swap.tag == 1 && tc_swap.proc == 0);
    assert(waitpid(-1, NULL, WNOHANG) == -1 && errno == ECHILD);

    close(spare);
    close(fx_b.fd);
    close(fx.fd);
}

int main(void) {
    int dir = open(".", O_DIRECTORY | O_CLOEXEC);
    assert(dir >= 3);
    Held stale = SEAL(member);
    Held changed = SEAL(failing);
    assert(dup3(changed.fd, stale.fd, O_CLOEXEC) == (int)stale.fd);
    Child refused = issue(stale, dir);
    assert(refused.tag == 1 && refused.proc == 0);
    assert(waitpid(-1, NULL, WNOHANG) == -1 && errno == ECHILD);
    close(changed.fd);
    cancel(dir);
    check_fixtures(dir);
    int status = execute(SEAL(member), dir, 41);
    int pass = execute(SEAL(passing), dir, 0);
    int fail = execute(SEAL(failing), dir, 1);
    printf("%d %d %d\n", status, pass, fail);
    close(dir);
}
