/* Linux x86-64 test host for `tools/self-hosting/cli_dev_control.hirsel`.
 *
 * Calls the real hidden `live_metadata` helper from
 * `tools/self-hosting/git-credential-x86_64.s` + `checker-stat-x86_64.s`,
 * serializes the raw 4-word facts and canonical path bytes into the `HDCDEV01`
 * frame (no policy decisions in C), and invokes the `native-object` Hirsel
 * entry (`hirsel_dev_control_main`, renamed from `main` with `llvm-objcopy`).
 *
 * Usage:
 *   dev-control-host --project DIR [--runtime DIR] [--probe-only]
 *       [--inject-other-owner-state] [--inject-other-owner-runtime]
 *       [--inject-wrong-dev] [--inject-wrong-ino] [--inject-run N]
 *       [--] [HIRSEL_ARGS...]
 */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

#define READ_HANDLE (1ULL << 32)
#define PATH_CAP 4096U

struct facts {
    uint64_t owned_by_caller;
    uint64_t mode;
    uint64_t device;
    uint64_t inode;
};

struct buffer {
    unsigned char *data;
    uint64_t len;
    uint64_t cap;
};

extern long live_metadata(uint64_t handle, struct facts *out, uint64_t run, struct buffer *buf);
extern long __real_checker_stat(int fd, uint64_t *facts);

#ifdef HAVE_HIRSEL_MAIN
__attribute__((noreturn)) extern void hirsel_dev_control_main(int argc, char **argv);
#endif

static unsigned g_calls = 0;
static int g_inject_other_owner = 0;
static int g_inject_wrong_dev = 0;
static int g_inject_wrong_ino = 0;

long __wrap_checker_stat(int fd, uint64_t *facts) {
    ++g_calls;
    long rc = __real_checker_stat(fd, facts);
    if (rc == 0 && g_inject_other_owner) {
        facts[4] ^= 0x80000000U;
    }
    if (rc == 0 && g_calls == 2) {
        if (g_inject_wrong_dev) {
            facts[0] += 1ULL;
        }
        if (g_inject_wrong_ino) {
            facts[1] += 1ULL;
        }
    }
    return rc;
}

static void put_u64_le(unsigned char *dst, uint64_t v) {
    for (unsigned i = 0; i < 8; ++i) {
        dst[i] = (unsigned char)((v >> (i * 8U)) & 0xffU);
    }
}

static int write_all_fd(int fd, const unsigned char *buf, size_t len) {
    size_t off = 0;
    while (off < len) {
        ssize_t n = write(fd, buf + off, len - off);
        if (n < 0) {
            if (errno == EINTR) {
                continue;
            }
            return -1;
        }
        off += (size_t)n;
    }
    return 0;
}

static uint64_t probe_dir_fd(
    int fd,
    uint64_t run_mode,
    int other_owner,
    int wrong_dev,
    int wrong_ino,
    struct facts *out,
    unsigned char *path_buf,
    uint64_t *path_len
) {
    struct buffer buf = {path_buf, 0, PATH_CAP};
    memset(out, 0, sizeof(*out));
    g_calls = 0;
    g_inject_other_owner = other_owner;
    g_inject_wrong_dev = wrong_dev;
    g_inject_wrong_ino = wrong_ino;
    long rc = live_metadata(READ_HANDLE | (uint64_t)(unsigned int)fd, out, run_mode, &buf);
    g_inject_other_owner = 0;
    g_inject_wrong_dev = 0;
    g_inject_wrong_ino = 0;
    if (rc != 0) {
        *path_len = 0;
        return (uint64_t)(-rc);
    }
    *path_len = buf.len;
    return 0;
}

int main(int argc, char **argv) {
    const char *project_path = NULL;
    const char *runtime_path = NULL;
    int probe_only = 0;
    int other_owner_state = 0;
    int other_owner_runtime = 0;
    int wrong_dev = 0;
    int wrong_ino = 0;
    uint64_t run_mode = 1;
    int idx = 1;

    while (idx < argc) {
        const char *arg = argv[idx];
        if (strcmp(arg, "--") == 0) {
            ++idx;
            break;
        } else if (strcmp(arg, "--project") == 0 && idx + 1 < argc) {
            project_path = argv[idx + 1];
            idx += 2;
        } else if (strcmp(arg, "--runtime") == 0 && idx + 1 < argc) {
            runtime_path = argv[idx + 1];
            idx += 2;
        } else if (strcmp(arg, "--probe-only") == 0) {
            probe_only = 1;
            ++idx;
        } else if (strcmp(arg, "--inject-other-owner-state") == 0) {
            other_owner_state = 1;
            ++idx;
        } else if (strcmp(arg, "--inject-other-owner-runtime") == 0) {
            other_owner_runtime = 1;
            ++idx;
        } else if (strcmp(arg, "--inject-wrong-dev") == 0) {
            wrong_dev = 1;
            ++idx;
        } else if (strcmp(arg, "--inject-wrong-ino") == 0) {
            wrong_ino = 1;
            ++idx;
        } else if (strcmp(arg, "--inject-run") == 0 && idx + 1 < argc) {
            run_mode = strtoull(argv[idx + 1], NULL, 10);
            idx += 2;
        } else {
            break;
        }
    }

    if (!project_path) {
        fprintf(stderr, "dev-control-host: --project DIR is required\n");
        return 64;
    }

    uint64_t flags = 0;
    struct facts proj = {0}, state = {0}, runtime = {0};
    uint64_t proj_err = 0, state_err = 0, runtime_err = 0;
    unsigned char proj_buf[PATH_CAP];
    unsigned char scratch_buf[PATH_CAP];
    uint64_t proj_len = 0, scratch_len = 0;

    int pfd = open(project_path, O_RDONLY | O_DIRECTORY | O_CLOEXEC);
    if (pfd < 0) {
        flags |= 8ULL;
        proj_err = (uint64_t)errno;
    } else {
        proj_err = probe_dir_fd(pfd, run_mode, 0, wrong_dev, wrong_ino, &proj, proj_buf, &proj_len);
        if (proj_err != 0) {
            flags |= 8ULL;
        } else {
            int sfd = openat(pfd, ".hirsel-dev", O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
            if (sfd < 0) {
                if (errno != ENOENT) {
                    flags |= 4ULL;
                    state_err = (uint64_t)errno;
                }
            } else {
                state_err = probe_dir_fd(sfd, 1, other_owner_state, 0, 0, &state, scratch_buf, &scratch_len);
                close(sfd);
                if (state_err != 0) {
                    flags |= 4ULL;
                } else {
                    flags |= 1ULL;
                }
            }
        }
        close(pfd);
    }

    if (runtime_path) {
        int rfd = open(runtime_path, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
        if (rfd < 0) {
            flags |= 16ULL;
            runtime_err = (uint64_t)errno;
        } else {
            runtime_err = probe_dir_fd(rfd, 1, other_owner_runtime, 0, 0, &runtime, scratch_buf, &scratch_len);
            close(rfd);
            if (runtime_err != 0) {
                flags |= 16ULL;
            } else {
                flags |= 2ULL;
            }
        }
    }

    unsigned char header[144];
    memcpy(header, "HDCDEV01", 8);
    put_u64_le(header + 8, flags);
    put_u64_le(header + 16, proj.owned_by_caller);
    put_u64_le(header + 24, proj.mode);
    put_u64_le(header + 32, proj.device);
    put_u64_le(header + 40, proj.inode);
    put_u64_le(header + 48, proj_err);
    put_u64_le(header + 56, state.owned_by_caller);
    put_u64_le(header + 64, state.mode);
    put_u64_le(header + 72, state.device);
    put_u64_le(header + 80, state.inode);
    put_u64_le(header + 88, state_err);
    put_u64_le(header + 96, runtime.owned_by_caller);
    put_u64_le(header + 104, runtime.mode);
    put_u64_le(header + 112, runtime.device);
    put_u64_le(header + 120, runtime.inode);
    put_u64_le(header + 128, runtime_err);
    put_u64_le(header + 136, proj_len);

    if (probe_only) {
        if (write_all_fd(STDOUT_FILENO, header, sizeof(header)) != 0 ||
            (proj_len > 0 && write_all_fd(STDOUT_FILENO, proj_buf, (size_t)proj_len) != 0)) {
            return 74;
        }
        return 0;
    }

#ifndef HAVE_HIRSEL_MAIN
    fprintf(stderr, "dev-control-host: built without HAVE_HIRSEL_MAIN\n");
    return 70;
#else
    int pipefd[2];
    if (pipe2(pipefd, O_CLOEXEC) != 0) {
        perror("pipe2");
        return 74;
    }
    if (write_all_fd(pipefd[1], header, sizeof(header)) != 0 ||
        (proj_len > 0 && write_all_fd(pipefd[1], proj_buf, (size_t)proj_len) != 0)) {
        close(pipefd[0]);
        close(pipefd[1]);
        return 74;
    }
    close(pipefd[1]);
    if (dup2(pipefd[0], STDIN_FILENO) < 0) {
        perror("dup2");
        close(pipefd[0]);
        return 74;
    }
    close(pipefd[0]);

    int extra = argc - idx;
    int out_argc = extra + 1;
    uintptr_t *stack = calloc((size_t)(out_argc + 2), sizeof(uintptr_t));
    if (!stack) {
        return 71;
    }
    /* Direct's `shell_start` checks `((uint64_t *)argv)[-1] == (uint64_t)argc`. */
    stack[0] = (uintptr_t)out_argc;
    stack[1] = (uintptr_t)"hirsel";
    for (int i = 0; i < extra; ++i) {
        stack[i + 2] = (uintptr_t)argv[idx + i];
    }
    stack[out_argc + 1] = 0;
    hirsel_dev_control_main(out_argc, (char **)&stack[1]);
#endif
}
