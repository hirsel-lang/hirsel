// Fixed dev-loop compiler output embedded by dir_view_laws.py. No input channel.
#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

typedef uint64_t u64;
typedef int64_t i64;
typedef struct { const void *data; u64 len, cap; } List;

#define DYNAMIC_GRANT (1ULL << 63)
#define DIR_READ_ONLY (1ULL << 62)
#define FILE_WRITE_ONLY (1ULL << 33)

extern i64 dir_view_grant(const char *path, u64 len, u64 ro, u64 rights, u64 *out);
extern i64 dir_view_create_executable(u64 dir, const char *name, u64 len, u64 *out_file, u64 *out_written);
extern i64 dir_view_restrict(u64 dir, u64 subset, u64 *out_dir);
extern i64 dir_view_descend(u64 dir, const char *path, u64 len, u64 *out_dir);
extern i64 dir_view_open_fd(u64 dir);
extern i64 dir_view_replace_executable(u64 dir, const char *from, u64 from_len, const char *to, u64 to_len);
extern i64 (*dir_view_test_fchmod)(int fd);

extern u64 probe_dir_grant(const List *path, u64 ro_bit);
extern i64 probe_dir_open(u64 dir, const List *path, u64 mode);
extern i64 probe_file_read(u64 file, List *buf);
extern i64 probe_file_write(u64 file, const List *buf);
extern i64 probe_file_close(u64 file);

extern const unsigned char _binary_app_start[], _binary_app_end[];

static i64 hook_bad_mode_0644(int fd) {
    return fchmod(fd, 0644) == 0 ? 0 : -errno;
}

static i64 hook_eperm(int fd) {
    (void)fd;
    return -EPERM;
}

static void write_all(u64 file, const unsigned char *data, u64 len) {
    List buf = { data, len, len };
    i64 rc = probe_file_write(file, &buf);
    assert(rc == 0);
}

static int run_file(const char *path) {
    pid_t pid = fork();
    assert(pid >= 0);
    if (pid == 0) {
        char *argv[] = { (char *)path, NULL };
        char *envp[] = { NULL };
        execve(path, argv, envp);
        _exit(errno == EACCES ? 126 : 127);
    }
    int status = 0;
    assert(waitpid(pid, &status, 0) == pid);
    assert(WIFEXITED(status));
    return WEXITSTATUS(status);
}

static mode_t mode_of(const char *path) {
    struct stat st;
    assert(lstat(path, &st) == 0);
    return st.st_mode;
}

static int exists(const char *path) {
    struct stat st;
    return lstat(path, &st) == 0;
}

extern u64 probe_proof_root(const List *path, u64 rights);
extern void probe_proof_dir(u64 result[3], u64 dir, const List *path);
extern void probe_proof_regular(u64 result[3], u64 dir, const List *name);

static void proof_reads(void) {
    // The verified entry gets its own fresh registry. An outside fd is not a view.
    int outside = open(".", O_PATH | O_DIRECTORY);
    assert(outside >= 0);
    assert(mkdir("scratch", 0700) == 0 && chdir("scratch") == 0);
    assert(mkdir("inner", 0700) == 0);
    int f = open("inner/value", O_WRONLY | O_CREAT | O_EXCL, 0600);
    assert(f >= 0 && write(f, "X", 1) == 1 && close(f) == 0);
    assert(link("inner/value", "../value") == 0);
    assert(symlink("../value", "link") == 0);
    assert(symlink("..", "out") == 0);
    u64 d = probe_proof_root(&(List){".", 1, 1}, 0), r[3];
    probe_proof_dir(r, d, &(List){"inner", 5, 5});
    assert(!r[0] && (r[1] >> 32) == 1);
    List value = {"value", 5, 5};
    probe_proof_regular(r, r[1], &value);
    assert(!r[0] && (r[1] >> 32) == 1);
    char c = 0;
    assert(read((int)r[1], &c, 1) == 1 && c == 'X' && close((int)r[1]) == 0);
    probe_proof_regular(r, (u64)outside, &value);
    assert(r[0] == 1 && r[1] == 1);
    probe_proof_regular(r, d, &(List){"../value", 8, 8});
    assert(r[0] == 1 && r[1] == 1);
    probe_proof_regular(r, d, &(List){"link", 4, 4});
    assert(r[0] == 1 && r[1] == 1);
    probe_proof_regular(r, d, &(List){"inner", 5, 5});
    assert(r[0] == 1 && r[1] == 1);
    for (const char **p = (const char *[]){"..", "inner/../..", "/", "out", NULL}; *p; ++p) {
        probe_proof_dir(r, d, &(List){*p, strlen(*p), strlen(*p)});
        assert(r[0] == 1 && r[1] == 1);
    }
    u64 file, written;
    assert(dir_view_create_executable(DYNAMIC_GRANT | 1, "x", 1, &file, &written) == -EACCES);
}

int main(void) {
    pid_t proof = fork();
    assert(proof >= 0);
    if (!proof) { proof_reads(); _exit(0); }
    int status;
    assert(waitpid(proof, &status, 0) == proof && WIFEXITED(status) && WEXITSTATUS(status) == 0);
    const unsigned char *app = _binary_app_start;
    u64 app_len = (u64)(_binary_app_end - _binary_app_start);
    assert(app_len > 64 && memcmp(app, "\x7f""ELF", 4) == 0);

    u64 out_f = 99, written = 99, out_d = 99;
    struct stat st;

    // 1. Forged designation before any grant is refused.
    assert(dir_view_create_executable(DYNAMIC_GRANT | 1ULL, "forged", 6, &out_f, &written) == -EACCES);
    assert(out_f == 0 && written == 0 && !exists("forged"));

    // 2. Ordinary Dir cannot call create_executable, and dir_open writes non-executable files.
    List dot = { ".", 1, 1 };
    u64 ordinary = probe_dir_grant(&dot, 0);
    assert((ordinary & DYNAMIC_GRANT) == 0);
    assert(dir_view_create_executable(ordinary, "ord-exec", 8, &out_f, &written) == -EACCES);
    assert(out_f == 0 && written == 0 && !exists("ord-exec"));
    assert(dir_view_open_fd(ordinary) == -EACCES);
    // Flipping guest-chosen bits on ordinary Dir cannot mint a DirView.
    assert(dir_view_create_executable(ordinary | 4ULL, "flip1", 5, &out_f, &written) == -EACCES);
    assert(dir_view_create_executable(ordinary | (1ULL << 34), "flip2", 5, &out_f, &written) == -EACCES);
    assert(dir_view_create_executable(ordinary | DYNAMIC_GRANT, "flip3", 5, &out_f, &written) == -EACCES);
    assert(!exists("flip1") && !exists("flip2") && !exists("flip3"));

    List plain_name = { "plain-app", 9, 9 };
    i64 pf = probe_dir_open(ordinary, &plain_name, 1);
    assert(pf > 0);
    write_all((u64)pf, app, app_len);
    assert(probe_file_close((u64)pf) == 0);
    assert((mode_of("plain-app") & 0111) == 0);
    assert(run_file("./plain-app") == 126); // EACCES: not executable

    // 3. Read-only DirView with creation rights is refused at grant time.
    assert(dir_view_grant(".", 1, 1, 4, &out_d) == -EACCES && out_d == 0);
    assert(dir_view_grant(".", 1, 1, 8, &out_d) == -EACCES && out_d == 0);
    assert(dir_view_grant(".", 1, 1, 12, &out_d) == -EACCES && out_d == 0);
    assert(dir_view_grant(".", 1, 0, 16, &out_d) == -EACCES && out_d == 0);
    assert(dir_view_grant("", 0, 0, 4, &out_d) == -EACCES && out_d == 0);
    assert(dir_view_grant("a\0b", 3, 0, 4, &out_d) == -EACCES && out_d == 0);

    // 4. Separate aliases for "." get distinct monotonic designations; never merged.
    u64 v_empty = 0, v_exec = 0, v_other = 0;
    assert(dir_view_grant(".", 1, 0, 0, &v_empty) == 0);
    assert(dir_view_grant(".", 1, 0, 4, &v_exec) == 0);
    assert(dir_view_grant(".", 1, 0, 1 | 2 | 8, &v_other) == 0);
    assert(v_empty == (DYNAMIC_GRANT | 1ULL));
    assert(v_exec == (DYNAMIC_GRANT | 2ULL));
    assert(v_other == (DYNAMIC_GRANT | 3ULL));

    // Empty and non-CreateExecutable views cannot create executables (even when v_exec exists on ".").
    assert(dir_view_create_executable(v_empty, "no1", 3, &out_f, &written) == -EACCES);
    assert(written == 0 && !exists("no1"));
    assert(dir_view_create_executable(v_other, "no2", 3, &out_f, &written) == -EACCES);
    assert(written == 0 && !exists("no2"));

    // Read-only alias (bit 62) strips CreateExecutable; flipping bit 32 fails lookup.
    assert(dir_view_create_executable(v_exec | DIR_READ_ONLY, "no3", 3, &out_f, &written) == -EACCES);
    assert(written == 0 && !exists("no3"));
    assert(dir_view_create_executable(v_exec | (1ULL << 32), "no4", 3, &out_f, &written) == -EACCES);
    assert(written == 0 && !exists("no4"));
    // Stripping bit 62 off a read-only grant cannot widen it.
    u64 v_ro = 0;
    assert(dir_view_grant(".", 1, 1, 3, &v_ro) == 0);
    assert((v_ro & DIR_READ_ONLY) != 0);
    assert(dir_view_restrict(v_ro & ~DIR_READ_ONLY, 4, &out_d) == -EACCES);

    // 5. Restrict: fresh monotonic id even for equal subset; narrowing removes CreateExecutable; widening refused.
    u64 v_eq = 0, v_narrow = 0;
    assert(dir_view_restrict(v_exec, 4, &v_eq) == 0);
    assert(v_eq != v_exec && (v_eq & ~DYNAMIC_GRANT) > (v_ro & ~(DYNAMIC_GRANT | DIR_READ_ONLY)));
    assert(dir_view_restrict(v_exec, 0, &v_narrow) == 0);
    assert(dir_view_restrict(v_narrow, 4, &out_d) == -EACCES);
    assert(dir_view_restrict(v_exec, 1 | 4, &out_d) == -EACCES);
    assert(dir_view_restrict(v_exec, 16, &out_d) == -EACCES);
    assert(dir_view_create_executable(v_narrow, "no5", 3, &out_f, &written) == -EACCES);
    assert(written == 0 && !exists("no5"));

    // 6. Real dev-loop build output under DirView(CreateExecutable): 0700 with NO manual chmod, runnable!
    u64 ef = 0;
    assert(dir_view_create_executable(v_exec, "built-app", 9, &ef, &written) == 0);
    assert(written == 0 && (ef & FILE_WRITE_ONLY) != 0 && (ef & (1ULL << 32)) == 0);
    // Write-only: read must fail with -EACCES.
    unsigned char rbuf[8];
    List rl = { rbuf, 0, 8 };
    assert(probe_file_read(ef, &rl) == -EACCES);
    write_all(ef, app, app_len);
    assert(probe_file_close(ef) == 0);
    assert((mode_of("built-app") & 0177777) == (S_IFREG | 0700));
    assert(run_file("./built-app") == 41);

    // 7. Equal-subset restricted view also works; descent inherits CreateExecutable and gets a fresh id.
    assert(mkdir("sub", 0700) == 0);
    assert(symlink("sub", "sub-link") == 0);
    u64 v_sub = 0;
    assert(dir_view_descend(v_eq, "sub", 3, &v_sub) == 0);
    assert(v_sub != v_eq && (v_sub & DYNAMIC_GRANT) != 0);
    assert(dir_view_create_executable(v_sub, "nested-app", 10, &ef, &written) == 0);
    write_all(ef, app, app_len);
    assert(probe_file_close(ef) == 0);
    assert((mode_of("sub/nested-app") & 0177777) == (S_IFREG | 0700));
    assert(run_file("./sub/nested-app") == 41);
    // Descent across symlink or ".." is refused (-ELOOP or -ENOTDIR, both map to Denied).
    assert(dir_view_descend(v_sub, "..", 2, &out_d) == -EACCES);
    i64 sl_rc = dir_view_descend(v_exec, "sub-link", 8, &out_d);
    assert(sl_rc == -ELOOP || sl_rc == -ENOTDIR);
    // Descent from read-only alias strips CreateExecutable.
    u64 v_sub_ro = 0;
    assert(dir_view_descend(v_exec | DIR_READ_ONLY, "sub", 3, &v_sub_ro) == 0);
    assert(dir_view_create_executable(v_sub_ro, "no6", 3, &out_f, &written) == -EACCES);
    assert(!exists("sub/no6"));

    // 8. dir_view_open_fd preserves ro bit 32 and drops extra rights.
    i64 ofd = dir_view_open_fd(v_exec);
    assert(ofd >= 0 && ((u64)ofd & (1ULL << 32)) == 0 && ((u64)ofd & ~0xffffffffULL) == 0);
    i64 ofd_ro = dir_view_open_fd(v_exec | DIR_READ_ONLY);
    assert(ofd_ro >= 0 && ((u64)ofd_ro & (1ULL << 32)) != 0);
    assert(dir_view_create_executable((u64)ofd, "no7", 3, &out_f, &written) == -EACCES);

    // 9. Occupied leaf (regular file and symlink) returns -EEXIST, written=0, untouched.
    assert(dir_view_create_executable(v_exec, "plain-app", 9, &out_f, &written) == -EEXIST);
    assert(written == 0 && (mode_of("plain-app") & 0111) == 0);
    assert(symlink("plain-app", "leaf-link") == 0);
    i64 ll_rc = dir_view_create_executable(v_exec, "leaf-link", 9, &out_f, &written);
    if (ll_rc != -EEXIST) {
        fprintf(stderr, "leaf-link returned %ld (expected -EEXIST=%d)\n", (long)ll_rc, -EEXIST);
        return 2;
    }
    assert(written == 0 && lstat("leaf-link", &st) == 0 && S_ISLNK(st.st_mode));

    // 10. Invalid component names return -EACCES, written=0.
    assert(dir_view_create_executable(v_exec, "", 0, &out_f, &written) == -EACCES && written == 0);
    assert(dir_view_create_executable(v_exec, ".", 1, &out_f, &written) == -EACCES && written == 0);
    assert(dir_view_create_executable(v_exec, "..", 2, &out_f, &written) == -EACCES && written == 0);
    assert(dir_view_create_executable(v_exec, "sub/x", 5, &out_f, &written) == -EACCES && written == 0 && !exists("sub/x"));
    assert(dir_view_create_executable(v_exec, "a\0b", 3, &out_f, &written) == -EACCES && written == 0);
    char toolong[1024];
    memset(toolong, 'a', sizeof(toolong));
    assert(dir_view_create_executable(v_exec, toolong, 1024, &out_f, &written) == -EACCES && written == 0);

    // 11. Post-create mode/verify failure returns written=1 (CreatedFailed) and never unlinks.
    dir_view_test_fchmod = hook_bad_mode_0644;
    assert(dir_view_create_executable(v_exec, "bad-mode", 8, &out_f, &written) == -EACCES);
    assert(out_f == 0 && written == 1 && exists("bad-mode") && (mode_of("bad-mode") & 0777) == 0644);
    dir_view_test_fchmod = hook_eperm;
    assert(dir_view_create_executable(v_exec, "eperm-mode", 10, &out_f, &written) == -EPERM);
    assert(out_f == 0 && written == 1 && exists("eperm-mode") && (mode_of("eperm-mode") & 0777) == 0600);
    dir_view_test_fchmod = NULL;

    // 12. Replace renames a created 0700 file over an occupied leaf and refuses any other source or view.
    List old_name = { "old-app", 7, 7 };
    i64 old_file = probe_dir_open(ordinary, &old_name, 1);
    assert(old_file > 0);
    write_all((u64)old_file, (const unsigned char *)"stale", 5);
    assert(probe_file_close((u64)old_file) == 0);
    assert(dir_view_create_executable(v_exec, "next-app", 8, &ef, &written) == 0);
    write_all(ef, app, app_len);
    assert(probe_file_close(ef) == 0);
    assert(symlink("next-app", "next-link") == 0);
    assert(dir_view_replace_executable(v_narrow, "next-app", 8, "old-app", 7) == -EACCES);
    assert(dir_view_replace_executable(v_exec | DIR_READ_ONLY, "next-app", 8, "old-app", 7) == -EACCES);
    assert(dir_view_replace_executable(ordinary, "next-app", 8, "old-app", 7) == -EACCES);
    assert(dir_view_replace_executable(v_exec, "plain-app", 9, "old-app", 7) == -EACCES);
    assert(dir_view_replace_executable(v_exec, "next-link", 9, "old-app", 7) == -EACCES);
    assert(dir_view_replace_executable(v_exec, "next-app", 8, "sub/x", 5) == -EACCES);
    assert(dir_view_replace_executable(v_exec, "..", 2, "old-app", 7) == -EACCES);
    assert(dir_view_replace_executable(v_exec, "absent", 6, "old-app", 7) == -ENOENT);
    assert(exists("next-app") && (mode_of("old-app") & 0111) == 0 && (mode_of("plain-app") & 0111) == 0);
    assert(dir_view_replace_executable(v_exec, "next-app", 8, "old-app", 7) == 0);
    assert(!exists("next-app") && (mode_of("old-app") & 0177777) == (S_IFREG | 0700));
    assert(run_file("./old-app") == 41);

    printf("dir_view ok: plain=126 built=41 nested=41 created_failed=1\n");
    return 0;
}
