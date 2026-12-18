#define _POSIX_C_SOURCE 200809L
#include "trust_roots.h"
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

typedef struct {
    size_t calls;
    size_t total;
    char buf[4096];
} log_t;

static void record(void *ctx, const uint8_t *data, size_t len) {
    log_t *log = ctx;
    log->calls++;
    assert(log->total + len < sizeof(log->buf));
    memcpy(log->buf + log->total, data, len);
    log->total += len;
    log->buf[log->total] = '\0';
}

static void count_only(void *ctx, const uint8_t *data, size_t len) {
    log_t *log = ctx;
    (void)data;
    log->calls++;
    log->total += len;
}

static void write_file(const char *path, const char *text) {
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, 0600);
    assert(fd >= 0);
    size_t n = strlen(text);
    assert(write(fd, text, n) == (ssize_t)n);
    assert(close(fd) == 0);
}

int main(void) {
    char tmpl[] = "/tmp/hs-trust-roots-XXXXXX";
    const char *tmp = getenv("TMPDIR");
    char dirbuf[512];
    if (tmp && tmp[0]) {
        int n = snprintf(dirbuf, sizeof(dirbuf), "%s/hs-trust-roots-XXXXXX", tmp);
        assert(n > 0 && (size_t)n < sizeof(dirbuf));
    } else {
        strcpy(dirbuf, tmpl);
    }
    char *root = mkdtemp(dirbuf);
    assert(root != NULL);

    char f1[600], f2[600], d1[600], d2[600], p[650];
    snprintf(f1, sizeof(f1), "%s/bundle1.pem", root);
    snprintf(f2, sizeof(f2), "%s/bundle2.pem", root);
    snprintf(d1, sizeof(d1), "%s/d1", root);
    snprintf(d2, sizeof(d2), "%s/d2", root);
    assert(mkdir(d1, 0700) == 0);
    assert(mkdir(d2, 0700) == 0);

    write_file(f1, "FIRST");
    write_file(f2, "SECOND");
    snprintf(p, sizeof(p), "%s/a.pem", d1);
    write_file(p, "ALPHA");
    snprintf(p, sizeof(p), "%s/a-link.0", d1);
    assert(symlink("a.pem", p) == 0);
    snprintf(p, sizeof(p), "%s/bundle-link.0", d1);
    assert(symlink(f1, p) == 0);
    snprintf(p, sizeof(p), "%s/dangling.0", d1);
    assert(symlink("missing.pem", p) == 0);
    snprintf(p, sizeof(p), "%s/subdir", d1);
    assert(mkdir(p, 0700) == 0);
    snprintf(p, sizeof(p), "%s/pipe", d1);
    assert(mkfifo(p, 0600) == 0);
    snprintf(p, sizeof(p), "%s/b.pem", d2);
    write_file(p, "BETA");

    // 1. Default selects first existing file and does not scan later files or dirs.
    char missing[600];
    snprintf(missing, sizeof(missing), "%s/nope.pem", root);
    const char *def_files[] = {missing, f1, f2};
    const char *def_dirs[] = {d1, d2};
    log_t log = {0};
    assert(hs_trust_read_pem_paths(NULL, NULL, def_files, 3, def_dirs, 2, record, &log) == 0);
    assert(log.calls == 1 && strcmp(log.buf, "FIRST") == 0);

    // 2. When no default file exists, scans first existing default dir, deduping symlinks and skipping fifo/subdir/dangling.
    const char *no_files[] = {missing};
    memset(&log, 0, sizeof(log));
    assert(hs_trust_read_pem_paths(NULL, NULL, no_files, 1, def_dirs, 2, record, &log) == 0);
    assert(log.calls == 2 && strstr(log.buf, "ALPHA") && strstr(log.buf, "FIRST"));

    // 3. Explicit env_file suppresses defaults even when missing or /dev/null.
    memset(&log, 0, sizeof(log));
    assert(hs_trust_read_pem_paths(missing, NULL, def_files, 3, def_dirs, 2, record, &log) == 0);
    assert(log.calls == 0);

    memset(&log, 0, sizeof(log));
    assert(hs_trust_read_pem_paths("", NULL, def_files, 3, def_dirs, 2, record, &log) == 0);
    assert(log.calls == 0);

    memset(&log, 0, sizeof(log));
    assert(hs_trust_read_pem_paths("/dev/null", NULL, def_files, 3, def_dirs, 2, record, &log) == 0);
    assert(log.calls == 0);

    // 4. env_file + colon-separated env_dir dedups symlink to env_file across dirs.
    char multi[1300];
    snprintf(multi, sizeof(multi), ":%s::%s:", d1, d2);
    memset(&log, 0, sizeof(log));
    assert(hs_trust_read_pem_paths(f1, multi, def_files, 3, def_dirs, 2, record, &log) == 0);
    assert(log.calls == 3 && strstr(log.buf, "FIRST") && strstr(log.buf, "ALPHA") && strstr(log.buf, "BETA"));

    // 5. Empty env_dir segments do not suppress defaults.
    memset(&log, 0, sizeof(log));
    assert(hs_trust_read_pem_paths(NULL, "::", def_files, 3, def_dirs, 2, record, &log) == 0);
    assert(log.calls == 1 && strcmp(log.buf, "FIRST") == 0);

    // 6. NULL callback rejected.
    assert(hs_trust_read_pem_paths(NULL, NULL, def_files, 3, def_dirs, 2, NULL, NULL) == EINVAL);

    // 7. System entry reads SSL_CERT_FILE.
    assert(setenv("SSL_CERT_FILE", f2, 1) == 0);
    assert(unsetenv("SSL_CERT_DIR") == 0);
    memset(&log, 0, sizeof(log));
    assert(hs_trust_read_system_pem(record, &log) == 0);
    assert(log.calls == 1 && strcmp(log.buf, "SECOND") == 0);

    // 8. System entry with both unset reads real host bundle when present.
    assert(unsetenv("SSL_CERT_FILE") == 0);
    memset(&log, 0, sizeof(log));
    assert(hs_trust_read_system_pem(count_only, &log) == 0);
    if (access("/etc/ssl/certs/ca-certificates.crt", R_OK) == 0) {
        assert(log.calls == 1 && log.total > 0);
    }

    // 9. Empty default file does not fall back to later files or dirs.
    char empty[600];
    snprintf(empty, sizeof(empty), "%s/empty.pem", root);
    write_file(empty, "");
    const char *empty_first[] = {empty, f1};
    memset(&log, 0, sizeof(log));
    assert(hs_trust_read_pem_paths(NULL, NULL, empty_first, 2, def_dirs, 2, record, &log) == 0);
    assert(log.calls == 0);

    // 10. Read-only cleanup of temp dir.
    unlink(empty);
    unlink(f1);
    unlink(f2);
    snprintf(p, sizeof(p), "%s/a.pem", d1); unlink(p);
    snprintf(p, sizeof(p), "%s/a-link.0", d1); unlink(p);
    snprintf(p, sizeof(p), "%s/bundle-link.0", d1); unlink(p);
    snprintf(p, sizeof(p), "%s/dangling.0", d1); unlink(p);
    snprintf(p, sizeof(p), "%s/pipe", d1); unlink(p);
    snprintf(p, sizeof(p), "%s/subdir", d1); rmdir(p);
    snprintf(p, sizeof(p), "%s/b.pem", d2); unlink(p);
    rmdir(d1);
    rmdir(d2);
    rmdir(root);
    return 0;
}
