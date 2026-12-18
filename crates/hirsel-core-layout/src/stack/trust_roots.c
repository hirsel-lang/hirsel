#define _POSIX_C_SOURCE 200809L
#include "trust_roots.h"
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

enum {
    MAX_FILE_BYTES = 16u * 1024u * 1024u,
    MAX_TOTAL_BYTES = 64u * 1024u * 1024u,
    MAX_SEEN_FILES = 16384u,
    READ_CHUNK = 16384u,
};

typedef struct {
    uint64_t dev;
    uint64_t ino;
} file_id_t;

typedef struct {
    file_id_t *ids;
    size_t count;
    size_t cap;
    size_t total_bytes;
} seen_t;

static int open_ro(const char *path) {
    for (;;) {
        int fd = open(path, O_RDONLY | O_CLOEXEC | O_NONBLOCK);
        if (fd >= 0 || errno != EINTR) {
            return fd;
        }
    }
}

static bool mark_seen(seen_t *seen, uint64_t dev, uint64_t ino, bool *added, int *err) {
    *added = false;
    for (size_t i = 0; i < seen->count; i++) {
        if (seen->ids[i].dev == dev && seen->ids[i].ino == ino) {
            return true;
        }
    }
    if (seen->count >= MAX_SEEN_FILES) {
        return true;
    }
    if (seen->count == seen->cap) {
        size_t next = seen->cap ? seen->cap * 2u : 32u;
        if (next > MAX_SEEN_FILES) {
            next = MAX_SEEN_FILES;
        }
        file_id_t *grown = realloc(seen->ids, next * sizeof(*grown));
        if (!grown) {
            *err = ENOMEM;
            return false;
        }
        seen->ids = grown;
        seen->cap = next;
    }
    seen->ids[seen->count].dev = dev;
    seen->ids[seen->count].ino = ino;
    seen->count++;
    *added = true;
    return true;
}

static int read_one(const char *path, bool allow_chr, seen_t *seen,
                    hs_trust_pem_fn on_file, void *ctx, bool *opened) {
    if (opened) {
        *opened = false;
    }
    if (!path || !path[0]) {
        return 0;
    }
    int fd = open_ro(path);
    if (fd < 0) {
        return 0;
    }
    struct stat st;
    if (fstat(fd, &st) != 0) {
        close(fd);
        return 0;
    }
    bool is_reg = S_ISREG(st.st_mode);
    bool is_chr = allow_chr && S_ISCHR(st.st_mode);
    if (!is_reg && !is_chr) {
        close(fd);
        return 0;
    }
    if (opened) {
        *opened = true;
    }
    if (is_reg) {
        bool added = false;
        int err = 0;
        if (!mark_seen(seen, (uint64_t)st.st_dev, (uint64_t)st.st_ino, &added, &err)) {
            close(fd);
            return err;
        }
        if (!added) {
            close(fd);
            return 0;
        }
        if (st.st_size == 0) {
            close(fd);
            return 0;
        }
    }
    if (seen->total_bytes >= MAX_TOTAL_BYTES) {
        close(fd);
        return 0;
    }
    size_t limit = MAX_FILE_BYTES;
    if (MAX_TOTAL_BYTES - seen->total_bytes < limit) {
        limit = MAX_TOTAL_BYTES - seen->total_bytes;
    }
    if (is_reg && st.st_size > 0 && (uint64_t)st.st_size > limit) {
        close(fd);
        return 0;
    }
    size_t cap = (is_reg && st.st_size > 0) ? (size_t)st.st_size : READ_CHUNK;
    if (cap > limit + 1u) {
        cap = limit + 1u;
    }
    uint8_t *buf = malloc(cap);
    if (!buf) {
        close(fd);
        return ENOMEM;
    }
    size_t len = 0;
    bool ok = true;
    for (;;) {
        if (len == cap) {
            if (len > limit) {
                ok = false;
                break;
            }
            size_t next = cap < limit ? cap * 2u : limit + 1u;
            if (next > limit + 1u) {
                next = limit + 1u;
            }
            uint8_t *grown = realloc(buf, next);
            if (!grown) {
                free(buf);
                close(fd);
                return ENOMEM;
            }
            buf = grown;
            cap = next;
        }
        ssize_t n = read(fd, buf + len, cap - len);
        if (n == 0) {
            break;
        }
        if (n < 0) {
            if (errno == EINTR) {
                continue;
            }
            ok = false;
            break;
        }
        len += (size_t)n;
        if (len > limit) {
            ok = false;
            break;
        }
    }
    close(fd);
    if (ok && len > 0) {
        seen->total_bytes += len;
        on_file(ctx, buf, len);
    }
    free(buf);
    return 0;
}

static int read_dir(const char *dir_path, seen_t *seen,
                    hs_trust_pem_fn on_file, void *ctx, bool *opened) {
    if (opened) {
        *opened = false;
    }
    DIR *dir = opendir(dir_path);
    if (!dir) {
        return 0;
    }
    if (opened) {
        *opened = true;
    }
    size_t dlen = strlen(dir_path);
    int rc = 0;
    struct dirent *ent;
    while ((ent = readdir(dir)) != NULL) {
        const char *name = ent->d_name;
        if (name[0] == '.' && (name[1] == '\0' || (name[1] == '.' && name[2] == '\0'))) {
            continue;
        }
        size_t nlen = strlen(name);
        if (dlen > SIZE_MAX - nlen - 2u) {
            continue;
        }
        char *full = malloc(dlen + nlen + 2u);
        if (!full) {
            rc = ENOMEM;
            break;
        }
        memcpy(full, dir_path, dlen);
        full[dlen] = '/';
        memcpy(full + dlen + 1u, name, nlen + 1u);
        rc = read_one(full, false, seen, on_file, ctx, NULL);
        free(full);
        if (rc != 0) {
            break;
        }
    }
    closedir(dir);
    return rc;
}

static bool has_nonempty_segment(const char *dirs) {
    if (!dirs) {
        return false;
    }
    const char *p = dirs;
    while (*p) {
        if (*p != ':') {
            return true;
        }
        p++;
    }
    return false;
}

static int read_dir_list(const char *dirs, seen_t *seen,
                         hs_trust_pem_fn on_file, void *ctx) {
    const char *p = dirs;
    while (*p) {
        const char *colon = strchr(p, ':');
        size_t seg = colon ? (size_t)(colon - p) : strlen(p);
        if (seg > 0) {
            char *copy = malloc(seg + 1u);
            if (!copy) {
                return ENOMEM;
            }
            memcpy(copy, p, seg);
            copy[seg] = '\0';
            int rc = read_dir(copy, seen, on_file, ctx, NULL);
            free(copy);
            if (rc != 0) {
                return rc;
            }
        }
        if (!colon) {
            break;
        }
        p = colon + 1;
    }
    return 0;
}

int hs_trust_read_pem_paths(
    const char *env_file,
    const char *env_dir,
    const char *const *default_files,
    size_t default_file_count,
    const char *const *default_dirs,
    size_t default_dir_count,
    hs_trust_pem_fn on_file,
    void *ctx) {
    if (!on_file) {
        return EINVAL;
    }
    seen_t seen = {0};
    int rc = 0;
    bool use_env_file = env_file != NULL;
    bool use_env_dir = has_nonempty_segment(env_dir);
    if (use_env_file || use_env_dir) {
        if (use_env_file) {
            rc = read_one(env_file, true, &seen, on_file, ctx, NULL);
        }
        if (rc == 0 && use_env_dir) {
            rc = read_dir_list(env_dir, &seen, on_file, ctx);
        }
        free(seen.ids);
        return rc;
    }
    bool found_file = false;
    for (size_t i = 0; i < default_file_count; i++) {
        bool opened = false;
        rc = read_one(default_files[i], false, &seen, on_file, ctx, &opened);
        if (rc != 0) {
            free(seen.ids);
            return rc;
        }
        if (opened) {
            found_file = true;
            break;
        }
    }
    if (!found_file) {
        for (size_t i = 0; i < default_dir_count; i++) {
            bool opened = false;
            rc = read_dir(default_dirs[i], &seen, on_file, ctx, &opened);
            if (rc != 0 || opened) {
                break;
            }
        }
    }
    free(seen.ids);
    return rc;
}

#if defined(__linux__)
static const char *const DEFAULT_FILES[] = {
    "/etc/ssl/certs/ca-certificates.crt",
    "/etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem",
    "/etc/pki/tls/certs/ca-bundle.crt",
    "/etc/ssl/ca-bundle.pem",
    "/etc/pki/tls/cacert.pem",
    "/etc/ssl/cert.pem",
    "/opt/etc/ssl/certs/ca-certificates.crt",
    "/etc/ssl/certs/cacert.pem",
};
static const char *const DEFAULT_DIRS[] = {
    "/etc/ssl/certs",
    "/etc/pki/tls/certs",
    "/etc/security/certificates",
};
#elif defined(__APPLE__)
static const char *const DEFAULT_FILES[] = {
    "/etc/ssl/cert.pem",
};
static const char *const DEFAULT_DIRS[] = {NULL};
#endif

int hs_trust_read_system_pem(hs_trust_pem_fn on_file, void *ctx) {
#if defined(__APPLE__)
    const char *const *dirs = NULL;
    size_t dir_count = 0;
    (void)DEFAULT_DIRS;
#else
    const char *const *dirs = DEFAULT_DIRS;
    size_t dir_count = sizeof(DEFAULT_DIRS) / sizeof(DEFAULT_DIRS[0]);
#endif
    return hs_trust_read_pem_paths(
        getenv("SSL_CERT_FILE"),
        getenv("SSL_CERT_DIR"),
        DEFAULT_FILES,
        sizeof(DEFAULT_FILES) / sizeof(DEFAULT_FILES[0]),
        dirs,
        dir_count,
        on_file,
        ctx);
}
