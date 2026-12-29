#pragma once
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static int ctl = -1, ack = -1;
static void perf_open(int argc, char **argv) {
    if (argc < 4 || strcmp(argv[argc-3], "--perf-fifo")) return;
    ctl = open(argv[argc-2], O_WRONLY);
    ack = open(argv[argc-1], O_RDONLY);
    if (ctl < 0 || ack < 0) abort();
}
static void toggle(const char *msg) {
    char buf[5];
    if (ctl >= 0 && (write(ctl, msg, strlen(msg)) != (ssize_t)strlen(msg) ||
        read(ack, buf, sizeof buf) != 5 || memcmp(buf, "ack\n", 5))) abort();
}
static int64_t now_ns(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts)) abort();
    return (int64_t)ts.tv_sec * 1000000000 + ts.tv_nsec;
}
static float *load(const char *dir, const char *row, const char *size, size_t n) {
    char path[4096];
    snprintf(path, sizeof path, "%s/%s-%s.f32", dir, row, size);
    FILE *f = fopen(path, "rb");
    float *out = (float *)malloc(n * sizeof(float));
    if (!f || !out || fread(out, sizeof(float), n, f) != n || fclose(f)) abort();
    return out;
}
static uint32_t digest = 2166136261u;
static void dump(FILE *f, const float *data, size_t n) {
    if (fwrite(data, sizeof(float), n, f) != n) abort();
    for (size_t i = 0; i < n; ++i) {
        uint32_t word;
        memcpy(&word, data+i, 4);
        digest = digest * 31 + word;
    }
}
static void report(FILE *f, const char *row, const char *size, int iters, int64_t ns) {
    if (fclose(f)) abort();
    printf("{\"row\":\"%s\",\"size\":\"%s\",\"iters\":%d,\"kernel_ns\":%lld,\"digest\":%u}\n",
           row, size, iters, (long long)ns, digest);
}
