#define _POSIX_C_SOURCE 200809L

#include <ctype.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static void die(const char *msg) {
    fprintf(stderr, "signal-helper: %s: %s\n", msg, strerror(errno));
    exit(2);
}

static void ordinary_delivery(void) {
    struct sigaction sa;
    memset(&sa, 0, sizeof(sa));
    sa.sa_handler = SIG_DFL;
    sigemptyset(&sa.sa_mask);
    sigaction(SIGHUP, &sa, NULL);
    sigaction(SIGTERM, &sa, NULL);
    sigset_t set;
    sigemptyset(&set);
    sigaddset(&set, SIGHUP);
    sigaddset(&set, SIGTERM);
    sigprocmask(SIG_UNBLOCK, &set, NULL);
}

static uint64_t mono_ms(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000ULL + (uint64_t)(ts.tv_nsec / 1000000L);
}

static int cmd_mkdir_private(int argc, char **argv) {
    for (int i = 2; i < argc; i++) {
        if (mkdir(argv[i], 0700) != 0 && errno != EEXIST) {
            die("mkdir");
        }
        if (chmod(argv[i], 0700) != 0) {
            die("chmod");
        }
    }
    return 0;
}

static int cmd_rename(const char *src, const char *dst) {
    if (rename(src, dst) != 0) {
        die("rename");
    }
    return 0;
}

static int cmd_identity(const char *path) {
    struct stat st;
    if (stat(path, &st) != 0) {
        die("stat");
    }
    printf("%llu:%llu\n", (unsigned long long)st.st_dev, (unsigned long long)st.st_ino);
    return 0;
}

static int cmd_hup_pending(const char *pid_str) {
    char path[128];
    snprintf(path, sizeof(path), "/proc/%s/status", pid_str);
    FILE *f = fopen(path, "r");
    if (!f) {
        die("open /proc/pid/status");
    }
    char line[512];
    int found = 0;
    int pending = 0;
    while (fgets(line, sizeof(line), f)) {
        if (strncmp(line, "ShdPnd:", 7) == 0) {
            unsigned long long mask = strtoull(line + 7, NULL, 16);
            pending = (mask & (1ULL << (SIGHUP - 1))) != 0;
            found = 1;
            break;
        }
    }
    fclose(f);
    if (!found) {
        fprintf(stderr, "signal-helper: no ShdPnd in %s\n", path);
        return 2;
    }
    printf("%d\n", pending);
    return 0;
}

typedef struct {
    char **items;
    size_t len;
    size_t cap;
} StrList;

static void sl_push(StrList *l, char *s) {
    if (l->len == l->cap) {
        size_t ncap = l->cap ? l->cap * 2 : 32;
        char **next = realloc(l->items, ncap * sizeof(char *));
        if (!next) {
            die("realloc");
        }
        l->items = next;
        l->cap = ncap;
    }
    l->items[l->len++] = s;
}

static int sl_contains(const StrList *l, const char *s) {
    for (size_t i = 0; i < l->len; i++) {
        if (strcmp(l->items[i], s) == 0) {
            return 1;
        }
    }
    return 0;
}

static int cmp_strptr(const void *a, const void *b) {
    const char *sa = *(const char *const *)a;
    const char *sb = *(const char *const *)b;
    return strcmp(sa, sb);
}

static void sl_free(StrList *l) {
    for (size_t i = 0; i < l->len; i++) {
        free(l->items[i]);
    }
    free(l->items);
}

static void scan_proc_net(const char *pid_str, const char *table, int is_unix, StrList *listening) {
    char path[128];
    snprintf(path, sizeof(path), "/proc/%s/%s", pid_str, table);
    FILE *f = fopen(path, "r");
    if (!f) {
        die("open /proc/pid/net");
    }
    char *line = NULL;
    size_t cap = 0;
    ssize_t n;
    int first = 1;
    while ((n = getline(&line, &cap, f)) != -1) {
        if (first) {
            first = 0;
            continue;
        }
        /* Split whitespace tokens; abstract unix names may contain NUL bytes, so stop at n. */
        const char *want_state = is_unix ? "00010000" : "0A";
        int inode_col = is_unix ? 6 : 9;
        int col = 0;
        ssize_t i = 0;
        int state_ok = 0;
        while (i < n && col <= inode_col) {
            while (i < n && (line[i] == ' ' || line[i] == '\t' || line[i] == '\r' || line[i] == '\n')) {
                i++;
            }
            if (i >= n) {
                break;
            }
            ssize_t start = i;
            while (i < n && line[i] != ' ' && line[i] != '\t' && line[i] != '\r' && line[i] != '\n') {
                i++;
            }
            size_t tlen = (size_t)(i - start);
            if (col == 3) {
                state_ok = (tlen == strlen(want_state) && memcmp(line + start, want_state, tlen) == 0);
                if (!state_ok) {
                    break;
                }
            } else if (col == inode_col && state_ok) {
                char buf[96];
                if (tlen < 64) {
                    memcpy(buf, "socket:[", 8);
                    memcpy(buf + 8, line + start, tlen);
                    buf[8 + tlen] = ']';
                    buf[9 + tlen] = '\0';
                    if (!sl_contains(listening, buf)) {
                        sl_push(listening, strdup(buf));
                    }
                }
                break;
            }
            col++;
        }
    }
    free(line);
    fclose(f);
}

static int cmd_listeners(const char *pid_str) {
    StrList listening = {0};
    scan_proc_net(pid_str, "net/tcp", 0, &listening);
    scan_proc_net(pid_str, "net/tcp6", 0, &listening);
    scan_proc_net(pid_str, "net/unix", 1, &listening);

    char fd_dir[128];
    snprintf(fd_dir, sizeof(fd_dir), "/proc/%s/fd", pid_str);
    DIR *d = opendir(fd_dir);
    if (!d) {
        die("opendir /proc/pid/fd");
    }
    StrList bound = {0};
    struct dirent *ent;
    while ((ent = readdir(d)) != NULL) {
        if (ent->d_name[0] == '.') {
            continue;
        }
        char link_path[384];
        snprintf(link_path, sizeof(link_path), "%s/%s", fd_dir, ent->d_name);
        char target[256];
        ssize_t r = readlink(link_path, target, sizeof(target) - 1);
        if (r < 0) {
            continue;
        }
        target[r] = '\0';
        if (sl_contains(&listening, target)) {
            size_t total = strlen(ent->d_name) + 1 + (size_t)r + 1;
            char *entry = malloc(total);
            if (!entry) {
                die("malloc");
            }
            snprintf(entry, total, "%s=%s", ent->d_name, target);
            sl_push(&bound, entry);
        }
    }
    closedir(d);

    qsort(bound.items, bound.len, sizeof(char *), cmp_strptr);
    for (size_t i = 0; i < bound.len; i++) {
        printf("%s\n", bound.items[i]);
    }
    sl_free(&bound);
    sl_free(&listening);
    return 0;
}

typedef struct {
    char *data;
    size_t len;
    size_t cap;
} Buf;

static void buf_append(Buf *b, const char *p, size_t n) {
    if (b->len + n + 1 > b->cap) {
        size_t ncap = b->cap ? b->cap * 2 : 4096;
        while (ncap < b->len + n + 1) {
            ncap *= 2;
        }
        char *next = realloc(b->data, ncap);
        if (!next) {
            die("realloc");
        }
        b->data = next;
        b->cap = ncap;
    }
    memcpy(b->data + b->len, p, n);
    b->len += n;
    b->data[b->len] = '\0';
}

static void buf_consume(Buf *b, size_t n) {
    if (n >= b->len) {
        b->len = 0;
        if (b->data) {
            b->data[0] = '\0';
        }
        return;
    }
    memmove(b->data, b->data + n, b->len - n);
    b->len -= n;
    b->data[b->len] = '\0';
}

static void emit_pipe_lines(Buf *pbuf, const char *prefix, int flush_remainder) {
    while (1) {
        char *nl = memchr(pbuf->data, '\n', pbuf->len);
        if (!nl) {
            break;
        }
        size_t llen = (size_t)(nl - pbuf->data);
        size_t trimmed = llen;
        while (trimmed > 0 && (pbuf->data[trimmed - 1] == '\r' || pbuf->data[trimmed - 1] == ' ' || pbuf->data[trimmed - 1] == '\t')) {
            if (strcmp(prefix, "OUT") == 0) {
                trimmed--;
            } else {
                break;
            }
        }
        if (strcmp(prefix, "STDERR") == 0 && trimmed > 0 && pbuf->data[trimmed - 1] == '\r') {
            trimmed--;
        }
        printf("%s ", prefix);
        if (trimmed > 0) {
            fwrite(pbuf->data, 1, trimmed, stdout);
        }
        putchar('\n');
        fflush(stdout);
        buf_consume(pbuf, llen + 1);
    }
    if (flush_remainder && pbuf->len > 0) {
        printf("%s ", prefix);
        fwrite(pbuf->data, 1, pbuf->len, stdout);
        putchar('\n');
        fflush(stdout);
        pbuf->len = 0;
    }
}

static void drain_child_pipe_nonblock(int pipe_fd, Buf *pbuf, const char *prefix, int *pipe_eof) {
    if (*pipe_eof || pipe_fd < 0) {
        return;
    }
    char tmp[4096];
    for (;;) {
        ssize_t r = read(pipe_fd, tmp, sizeof(tmp));
        if (r > 0) {
            buf_append(pbuf, tmp, (size_t)r);
            emit_pipe_lines(pbuf, prefix, 0);
        } else if (r == 0) {
            emit_pipe_lines(pbuf, prefix, 1);
            *pipe_eof = 1;
            break;
        } else if (errno == EAGAIN || errno == EWOULDBLOCK) {
            break;
        } else if (errno == EINTR) {
            continue;
        } else {
            *pipe_eof = 1;
            break;
        }
    }
}

static int child_has_open_stat(pid_t pid, const struct stat *want) {
    char fd_dir[128];
    snprintf(fd_dir, sizeof(fd_dir), "/proc/%d/fd", (int)pid);
    DIR *d = opendir(fd_dir);
    if (!d) {
        return 0;
    }
    struct dirent *ent;
    int matched = 0;
    while ((ent = readdir(d)) != NULL) {
        if (ent->d_name[0] == '.') {
            continue;
        }
        char link_path[384];
        snprintf(link_path, sizeof(link_path), "%s/%s", fd_dir, ent->d_name);
        struct stat st;
        if (stat(link_path, &st) == 0 && st.st_dev == want->st_dev && st.st_ino == want->st_ino) {
            matched = 1;
            break;
        }
    }
    closedir(d);
    return matched;
}

static int write_all_fd(int fd, const char *p, size_t n) {
    size_t off = 0;
    while (off < n) {
        ssize_t w = write(fd, p + off, n - off);
        if (w < 0) {
            if (errno == EINTR) {
                continue;
            }
            return -1;
        }
        off += (size_t)w;
    }
    return 0;
}

static int ensure_stdin_bytes(Buf *in, size_t need) {
    char tmp[4096];
    while (in->len < need) {
        ssize_t r = read(STDIN_FILENO, tmp, sizeof(tmp));
        if (r > 0) {
            buf_append(in, tmp, (size_t)r);
        } else if (r == 0) {
            return -1;
        } else if (errno == EINTR) {
            continue;
        } else {
            return -1;
        }
    }
    return 0;
}

static int run_supervised(int is_hup, const char *cwd, const char *image, const char *arg) {
    if (cwd && chdir(cwd) != 0) {
        die("chdir");
    }
    int pipefd[2];
    if (pipe(pipefd) != 0) {
        die("pipe");
    }
    pid_t pid = fork();
    if (pid < 0) {
        die("fork");
    }
    if (pid == 0) {
        close(pipefd[0]);
        ordinary_delivery();
        int devnull = open("/dev/null", O_RDWR);
        if (devnull < 0) {
            _exit(127);
        }
        dup2(devnull, STDIN_FILENO);
        if (is_hup) {
            dup2(devnull, STDOUT_FILENO);
            dup2(pipefd[1], STDERR_FILENO);
        } else {
            dup2(pipefd[1], STDOUT_FILENO);
        }
        close(devnull);
        close(pipefd[1]);
        char *argv_child[3];
        argv_child[0] = (char *)image;
        argv_child[1] = (char *)arg;
        argv_child[2] = NULL;
        execv(image, argv_child);
        _exit(127);
    }
    close(pipefd[1]);
    int flags = fcntl(pipefd[0], F_GETFL, 0);
    if (flags >= 0) {
        fcntl(pipefd[0], F_SETFL, flags | O_NONBLOCK);
    }

    printf("PID %d\n", (int)pid);
    fflush(stdout);

    const char *prefix = is_hup ? "STDERR" : "OUT";
    Buf pbuf = {0};
    Buf ibuf = {0};
    int pipe_eof = 0;
    int stdin_eof = 0;
    int hold_fd = -1;
    int reaped = 0;
    int exit_code = 0;

    while (!pipe_eof) {
        /* Process any complete commands already buffered from stdin. */
        while (!stdin_eof) {
            char *nl = ibuf.data ? memchr(ibuf.data, '\n', ibuf.len) : NULL;
            if (!nl) {
                break;
            }
            size_t llen = (size_t)(nl - ibuf.data);
            char *cmd = malloc(llen + 1);
            if (!cmd) {
                die("malloc");
            }
            memcpy(cmd, ibuf.data, llen);
            cmd[llen] = '\0';
            buf_consume(&ibuf, llen + 1);

            if (strncmp(cmd, "SIGQUEUE ", 9) == 0) {
                int marker = atoi(cmd + 9);
                int wstatus = 0;
                pid_t wr = waitpid(pid, &wstatus, WNOHANG);
                if (wr != 0) {
                    printf("ERR child already exited\n");
                } else {
                    union sigval sv;
                    memset(&sv, 0, sizeof(sv));
                    sv.sival_int = marker;
                    if (sigqueue(pid, SIGHUP, sv) == 0) {
                        printf("OK\n");
                    } else {
                        printf("ERR sigqueue errno=%d\n", errno);
                    }
                }
                fflush(stdout);
            } else if (strncmp(cmd, "KILL ", 5) == 0) {
                int sig = atoi(cmd + 5);
                int wstatus = 0;
                pid_t wr = waitpid(pid, &wstatus, WNOHANG);
                if (wr != 0) {
                    printf("ERR child already exited\n");
                } else if (kill(pid, sig) == 0) {
                    printf("OK\n");
                } else {
                    printf("ERR kill errno=%d\n", errno);
                }
                fflush(stdout);
            } else if (is_hup && strncmp(cmd, "HOLD ", 5) == 0) {
                const char *fifo = cmd + 5;
                if (hold_fd >= 0) {
                    close(hold_fd);
                    hold_fd = -1;
                }
                unlink(fifo);
                if (mkfifo(fifo, 0600) != 0) {
                    printf("ERR mkfifo errno=%d\n", errno);
                    fflush(stdout);
                } else {
                    hold_fd = open(fifo, O_RDWR);
                    if (hold_fd < 0) {
                        printf("ERR open fifo errno=%d\n", errno);
                        fflush(stdout);
                    } else {
                        struct stat hst;
                        fstat(hold_fd, &hst);
                        int wstatus = 0;
                        if (waitpid(pid, &wstatus, WNOHANG) != 0) {
                            close(hold_fd);
                            hold_fd = -1;
                            printf("ERR child already exited\n");
                            fflush(stdout);
                        } else if (kill(pid, SIGHUP) != 0) {
                            close(hold_fd);
                            hold_fd = -1;
                            printf("ERR kill HUP errno=%d\n", errno);
                            fflush(stdout);
                        } else {
                            uint64_t deadline = mono_ms() + 30000ULL;
                            int opened = 0;
                            while (mono_ms() < deadline) {
                                drain_child_pipe_nonblock(pipefd[0], &pbuf, prefix, &pipe_eof);
                                if (child_has_open_stat(pid, &hst)) {
                                    opened = 1;
                                    break;
                                }
                                struct pollfd hp = { .fd = pipefd[0], .events = POLLIN };
                                poll(&hp, pipe_eof ? 0 : 1, 2);
                            }
                            if (opened) {
                                printf("HELD\n");
                            } else {
                                close(hold_fd);
                                hold_fd = -1;
                                printf("ERR no attempt opened reload.json\n");
                            }
                            fflush(stdout);
                        }
                    }
                }
            } else if (is_hup && strncmp(cmd, "WRITE ", 6) == 0) {
                size_t want_len = (size_t)strtoull(cmd + 6, NULL, 10);
                if (ensure_stdin_bytes(&ibuf, want_len) != 0) {
                    printf("ERR truncated write payload\n");
                    fflush(stdout);
                } else if (hold_fd < 0) {
                    buf_consume(&ibuf, want_len);
                    printf("ERR no held fifo\n");
                    fflush(stdout);
                } else {
                    int werr = write_all_fd(hold_fd, ibuf.data, want_len);
                    buf_consume(&ibuf, want_len);
                    close(hold_fd);
                    hold_fd = -1;
                    if (werr == 0) {
                        printf("WROTE\n");
                    } else {
                        printf("ERR write fifo errno=%d\n", errno);
                    }
                    fflush(stdout);
                }
            } else if (strcmp(cmd, "CLOSE") == 0) {
                free(cmd);
                if (hold_fd >= 0) {
                    close(hold_fd);
                    hold_fd = -1;
                }
                int wstatus = 0;
                if (waitpid(pid, &wstatus, WNOHANG) == 0) {
                    kill(pid, SIGKILL);
                    waitpid(pid, &wstatus, 0);
                }
                reaped = 1;
                pipe_eof = 1;
                break;
            } else {
                printf("ERR unknown command %s\n", cmd);
                fflush(stdout);
            }
            free(cmd);
        }

        if (pipe_eof) {
            break;
        }

        struct pollfd fds[2];
        nfds_t nfds = 0;
        fds[nfds].fd = pipefd[0];
        fds[nfds].events = POLLIN;
        nfds++;
        if (!stdin_eof) {
            fds[nfds].fd = STDIN_FILENO;
            fds[nfds].events = POLLIN;
            nfds++;
        }
        int pr = poll(fds, nfds, 100);
        if (pr < 0) {
            if (errno == EINTR) {
                continue;
            }
            break;
        }
        if (fds[0].revents & (POLLIN | POLLHUP | POLLERR)) {
            drain_child_pipe_nonblock(pipefd[0], &pbuf, prefix, &pipe_eof);
        }
        if (!stdin_eof && nfds > 1 && (fds[1].revents & (POLLIN | POLLHUP | POLLERR))) {
            char tmp[4096];
            ssize_t r = read(STDIN_FILENO, tmp, sizeof(tmp));
            if (r > 0) {
                buf_append(&ibuf, tmp, (size_t)r);
            } else if (r == 0) {
                stdin_eof = 1;
                if (hold_fd >= 0) {
                    close(hold_fd);
                    hold_fd = -1;
                }
                int wstatus = 0;
                if (waitpid(pid, &wstatus, WNOHANG) == 0) {
                    kill(pid, SIGKILL);
                    waitpid(pid, &wstatus, 0);
                }
                reaped = 1;
                break;
            }
        }
    }

    if (hold_fd >= 0) {
        close(hold_fd);
    }
    close(pipefd[0]);
    if (!reaped) {
        int wstatus = 0;
        while (waitpid(pid, &wstatus, 0) < 0 && errno == EINTR) {}
        if (WIFEXITED(wstatus)) {
            exit_code = WEXITSTATUS(wstatus);
        } else if (WIFSIGNALED(wstatus)) {
            exit_code = -WTERMSIG(wstatus);
        }
        printf("EXIT %d\n", exit_code);
        fflush(stdout);
    }
    free(pbuf.data);
    free(ibuf.data);
    return 0;
}

int main(int argc, char **argv) {
    if (argc < 2) {
        fprintf(stderr, "usage: signal-helper <mkdir-private|identity|hup-pending|listeners|run-direct|run-hup> ...\n");
        return 2;
    }
    if (strcmp(argv[1], "mkdir-private") == 0) {
        return cmd_mkdir_private(argc, argv);
    }
    if (strcmp(argv[1], "rename") == 0 && argc == 4) {
        return cmd_rename(argv[2], argv[3]);
    }
    if (strcmp(argv[1], "identity") == 0 && argc == 3) {
        return cmd_identity(argv[2]);
    }
    if (strcmp(argv[1], "hup-pending") == 0 && argc == 3) {
        return cmd_hup_pending(argv[2]);
    }
    if (strcmp(argv[1], "listeners") == 0 && argc == 3) {
        return cmd_listeners(argv[2]);
    }
    if (strcmp(argv[1], "run-direct") == 0 && argc == 4) {
        return run_supervised(0, NULL, argv[2], argv[3]);
    }
    if (strcmp(argv[1], "run-hup") == 0 && argc == 5) {
        return run_supervised(1, argv[2], argv[3], argv[4]);
    }
    fprintf(stderr, "signal-helper: invalid arguments\n");
    return 2;
}
