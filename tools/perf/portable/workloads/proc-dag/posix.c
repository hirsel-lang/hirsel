#define _GNU_SOURCE
#include <assert.h>
#include <fcntl.h>
#include <poll.h>
#include <pthread.h>
#include <signal.h>
#include <spawn.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

static uint8_t transcript[8][64][3];

static void *chain(void *arg) {
    unsigned lane = (uintptr_t)arg;
    uint8_t prior = lane;
    for (unsigned i = 0; i < 64; ++i) {
        int in[2], out[2], err[2];
        assert(pipe2(in, O_CLOEXEC) == 0);
        assert(pipe2(out, O_CLOEXEC) == 0);
        assert(pipe2(err, O_CLOEXEC) == 0);
        posix_spawn_file_actions_t io;
        assert(posix_spawn_file_actions_init(&io) == 0);
        assert(posix_spawn_file_actions_adddup2(&io, in[0], 0) == 0);
        assert(posix_spawn_file_actions_adddup2(&io, out[1], 1) == 0);
        assert(posix_spawn_file_actions_adddup2(&io, err[1], 2) == 0);
        pid_t pid;
        char *argv[] = {"node", NULL}, *env[] = {NULL};
        assert(posix_spawn(&pid, "target/node", &io, NULL, argv, env) == 0);
        posix_spawn_file_actions_destroy(&io);
        close(in[0]);
        close(out[1]);
        close(err[1]);
        uint8_t *row = transcript[lane][i];
        assert(write(in[1], (uint8_t[]){prior, i}, 2) == 2);
        assert(read(out[0], row, 1) == 1);
        assert(read(err[0], row + 1, 1) == 1);
        if (i == 63) {
            struct pollfd ready = {.fd = out[0], .events = POLLIN};
            assert(poll(&ready, 1, 5) == 0);
            assert(kill(pid, SIGKILL) == 0);
        }
        int status;
        assert(waitpid(pid, &status, 0) == pid);
        if (i == 63) {
            assert(WIFSIGNALED(status) && WTERMSIG(status) == SIGKILL);
            row[2] = 137;
        } else {
            assert(WIFEXITED(status));
            row[2] = WEXITSTATUS(status);
        }
        uint8_t extra;
        assert(read(out[0], &extra, 1) == 0);
        assert(read(err[0], &extra, 1) == 0);
        close(in[1]);
        close(out[0]);
        close(err[0]);
        prior = row[0];
    }
    return NULL;
}

int main(int argc, char **argv) {
    bool json = argc > 2;
    assert(argc == 2 || (argc == 4 && !strcmp(argv[2], "json")));
    unsigned rounds = json ? atoi(argv[3]) : 1;
    uint64_t h = 0xcbf29ce484222325u;
    alarm(60);
    for (unsigned round = 0; round < rounds; ++round) {
        if (!strcmp(argv[1], "1")) {
            for (uintptr_t i = 0; i < 8; ++i) chain((void *)i);
        } else {
            assert(!strcmp(argv[1], "8"));
            pthread_t threads[8];
            for (uintptr_t i = 0; i < 8; ++i)
                assert(pthread_create(&threads[i], NULL, chain, (void *)i) == 0);
            for (unsigned i = 0; i < 8; ++i)
                assert(pthread_join(threads[i], NULL) == 0);
        }
        const uint8_t *b = &transcript[0][0][0];
        for (size_t i = 0; i < sizeof transcript; ++i) h = (h ^ b[i]) * 0x100000001b3u;
    }
    if (json) {
        printf("{\"bytes\":%zu,\"units\":%zu,\"digest\":\"%lu\"}\n", rounds * sizeof transcript,
               rounds * sizeof transcript / 3, (unsigned long)h);
        return 0;
    }
    return fwrite(transcript, sizeof transcript, 1, stdout) != 1;
}
