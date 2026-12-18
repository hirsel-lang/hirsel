// Synthetic Linux arm64 guest fixture. Run the exact client from the
// initramfs with only the socket directory on 8 and the project as cwd.
#define _GNU_SOURCE
#undef NDEBUG
#include <assert.h>
#include <fcntl.h>
#include <inttypes.h>
#include <poll.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <unistd.h>

static int listener;

static void respond(const char *request, const char *reply) {
    struct pollfd p = {.fd = listener, .events = POLLIN};
    assert(poll(&p, 1, 5000) == 1);
    int fd = accept(listener, NULL, NULL);
    assert(fd >= 0);
    char wire[64];
    size_t n = strlen(request);
    assert(n < sizeof(wire));
    // MSG_WAITALL for one extra byte requires EOF from shutdown_write.
    assert(recv(fd, wire, n + 1, MSG_WAITALL) == (ssize_t)n);
    assert(!memcmp(wire, request, n));
    assert(write(fd, reply, strlen(reply)) == (ssize_t)strlen(reply));
    assert(!close(fd));
}

static void command(const char *cmd, const char *arg, const char *wire, int status, int pass_fd) {
    int out[2];
    assert(!pipe2(out, O_CLOEXEC));
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        assert(dup2(out[1], 1) == 1);
        close(3);  // the VM harness outcome stream
        close(8);
        if (pass_fd) {
            int dir = open("runtime", O_RDONLY | O_DIRECTORY);
            assert(dir >= 0 && dup2(dir, 8) == 8);
            if (dir != 8) close(dir);
        }
        assert(!chdir("alias"));
        char *const argv[] = {"/client", "--json", (char *)cmd, (char *)arg, NULL};
        char *const env[] = {NULL};
        execve(argv[0], argv, env);
        _exit(127);
    }
    close(out[1]);
    if (wire) {
        if (!strcmp(wire, "stop")) {
            respond(wire, "{\"session\":\"a\"}");
            respond("status", "{\"session\":\"a\"}");
            respond("status", "{\"session\":\"b\"}");
        } else {
            respond(wire, "{\"address\":\"127.0.0.1:11\",\"name\":\"snap\"}");
        }
    }
    struct pollfd expected[] = {{.fd = out[0], .events = POLLIN}, {.fd = listener, .events = POLLIN}};
    assert(poll(expected, 2, 5000) > 0 && !expected[1].revents);
    char data[4096] = {0};
    ssize_t n = read(out[0], data, sizeof(data) - 1);
    assert(n >= 0 && read(out[0], data + n, 1) == 0);
    close(out[0]);
    int result;
    assert(waitpid(pid, &result, 0) == pid);
    if (!WIFEXITED(result) || WEXITSTATUS(result) != status)
        fprintf(stderr, "%s status %d, expected %d: %s\n", cmd, result, status, data);
    assert(WIFEXITED(result) && WEXITSTATUS(result) == status);
    if (!status) {
        assert(strstr(data, "\"directory\":\"/work/project\""));
        assert(strstr(data, "\"effect\":\"committed\""));
    } else if (status == 1) {
        assert(strstr(data, "\"code\":\"denied\""));
    } else {
        assert(status == 103 && !n);
    }
    struct pollfd p = {.fd = listener, .events = POLLIN};
    assert(!poll(&p, 1, 0));
}

int main(void) {
    assert(!mkdir("runtime", 0700) && !mkdir("project", 0700));
    assert(!symlink("project", "alias"));
    const char *state = "project/.hirsel-dev";
    assert(!mkdir(state, 0700));
    struct stat st;
    assert(!stat("project", &st));
    struct sockaddr_un addr = {.sun_family = AF_UNIX};
    // PATH_HASH is the SHA-256 prefix of the guest's canonical /work/project.
    int n = snprintf(addr.sun_path, sizeof(addr.sun_path), "runtime/dev-%jx-%jx-%s.sock",
                     (uintmax_t)st.st_dev, (uintmax_t)st.st_ino, PATH_HASH);
    assert(n > 0 && (size_t)n < sizeof(addr.sun_path));
    listener = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    assert(listener >= 0 && !bind(listener, (struct sockaddr *)&addr, sizeof(addr)));
    assert(!listen(listener, 4));
    command("dev link hold", "both", "link hold both", 0, 1);
    command("dev link open", NULL, "link open", 0, 1);
    command("dev link cut", NULL, "link cut", 0, 1);
    command("dev checkpoint", "snap", "checkpoint snap", 0, 1);
    command("dev restore", "snap", "restore snap", 0, 1);
    command("dev stop", NULL, "stop", 0, 1);
    command("dev link open", NULL, NULL, 103, 0);
    assert(!chmod(state, 0750));
    command("dev link open", NULL, NULL, 1, 1);
    assert(!chmod(state, 0700) && !chown(state, 123, 123));
    command("dev link open", NULL, NULL, 1, 1);
    assert(!rmdir(state) && !symlink("../runtime", state));
    command("dev link open", NULL, NULL, 1, 1);
    assert(!unlink(state));
    int regular = open(state, O_CREAT | O_EXCL | O_WRONLY, 0600);
    assert(regular >= 0 && !close(regular));
    command("dev link open", NULL, NULL, 1, 1);
    puts("arm64 dev control: 6 commands, canonical alias, owner/mode, kind and missing fd passed");
}
