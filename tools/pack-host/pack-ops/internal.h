#ifndef HIRSEL_PACK_INTERNAL_H
#define HIRSEL_PACK_INTERNAL_H

#define _GNU_SOURCE
#include "native.h"
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <stdbool.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

enum { MAX_RIGHTS = 16 };
enum Kind { STREAM, DIRECTORY, INPUT, STDERR_PIPE, TELEMETRY, TCP, UDP, OPERATOR, ENTRY_PIPE };
enum State { OWNED, SENDING, RECEIVING, COMPLETE, BROKEN };

typedef struct {
    int fd;
    enum State state;
    int rights[MAX_RIGHTS];
    unsigned count, limit;
    uint8_t prefix[4];
    uint64_t cursor, cap;
    bool image;
#ifdef __APPLE__
    char image_dir[64];
    char program[96];
#endif
} Handle;

static inline Handle *own(int fd) {
    if (fd < 0) return NULL;
    Handle *h = calloc(1, sizeof(*h));
    if (h) h->fd = fd;
    else close(fd);
    return h;
}

static inline bool readable(int flags) {
#ifdef O_PATH
    if (flags & O_PATH) return false;
#endif
    return flags >= 0 && (flags & O_ACCMODE) == O_RDONLY;
}

#endif
