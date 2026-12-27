#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

static int perf_fifo_ready(const char *ctl, const char *ack) {
    struct stat st;
    return ctl && ack && stat(ctl, &st) == 0 && stat(ack, &st) == 0;
}

static int perf_toggle(const char *ctl, const char *ack, const char *cmd) {
    int wfd = open(ctl, O_WRONLY);
    if (wfd < 0) return -1;
    size_t len = strlen(cmd);
    size_t off = 0;
    while (off < len) {
        ssize_t n = write(wfd, cmd + off, len - off);
        if (n <= 0) { close(wfd); return -1; }
        off += (size_t)n;
    }
    if (close(wfd) != 0) return -1;

    int rfd = open(ack, O_RDONLY);
    if (rfd < 0) return -1;
    unsigned char buf[5];
    size_t got = 0;
    while (got < 5) {
        ssize_t n = read(rfd, buf + got, 5 - got);
        if (n <= 0) { close(rfd); return -1; }
        got += (size_t)n;
    }
    if (close(rfd) != 0) return -1;
    if (memcmp(buf, "ack\n\0", 5) != 0) return -1;
    return 0;
}
#include <jpeglib.h>
#include <openssl/sha.h>

static uint64_t now(void)
{
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t)) exit(1);
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

static size_t decode(unsigned char *input, size_t length, unsigned char **answer)
{
    struct jpeg_decompress_struct d;
    struct jpeg_error_mgr errors;
    d.err = jpeg_std_error(&errors);
    jpeg_create_decompress(&d);
    jpeg_mem_src(&d, input, length);
    if (jpeg_read_header(&d, TRUE) != JPEG_HEADER_OK) exit(1);
    d.dct_method = JDCT_ISLOW;
    d.do_fancy_upsampling = TRUE;
    d.out_color_space = JCS_EXT_RGBA;
    if (!jpeg_start_decompress(&d)) exit(1);
    size_t stride = (size_t)d.output_width * 4;
    size_t size = stride * d.output_height;
    unsigned char *pixels = malloc(size);
    if (!pixels) exit(1);
    while (d.output_scanline < d.output_height) {
        JSAMPROW rows[16];
        JDIMENSION n = d.output_height - d.output_scanline;
        if (n > 16) n = 16;
        for (JDIMENSION i = 0; i < n; i++)
            rows[i] = pixels + (d.output_scanline + i) * stride;
        if (!jpeg_read_scanlines(&d, rows, n)) exit(1);
    }
    if (!jpeg_finish_decompress(&d) || errors.num_warnings) exit(1);
    jpeg_destroy_decompress(&d);
    free(*answer);
    *answer = pixels;
    return size;
}

int main(int argc, char **argv)
{
    if (argc != 3 && argc != 5) return 2;
    int passes = atoi(argv[2]);
    if (passes < 1 || passes > 100000) return 2;
    FILE *f = fopen(argv[1], "rb");
    if (!f || fseek(f, 0, SEEK_END)) return 1;
    long size = ftell(f);
    if (size <= 0 || fseek(f, 0, SEEK_SET)) return 1;
    unsigned char *input = malloc(size), *answer = NULL;
    if (!input || fread(input, 1, size, f) != (size_t)size || fclose(f)) return 1;

    int fifo = argc == 5 && perf_fifo_ready(argv[3], argv[4]);
    size_t bytes = 0;
    if (fifo && perf_toggle(argv[3], argv[4], "enable\n")) return 1;
    uint64_t start = now();
    for (int i = 0; i < passes; i++)
        bytes = decode(input, size, &answer);
    uint64_t ns = now() - start;
    if (fifo && perf_toggle(argv[3], argv[4], "disable\n")) return 1;

    unsigned char hash[SHA256_DIGEST_LENGTH];
    if (!SHA256(answer, bytes, hash)) return 1;
    free(input);
    free(answer);
    if (passes > 1) printf("{\"sha256\":\"");
    for (size_t i = 0; i < sizeof(hash); i++) printf("%02x", hash[i]);
    if (passes > 1) {
        size_t pixels = passes * (bytes / 4);
        printf("\",\"pixels\":%zu,\"kernel_ns\":%lu,\"mp_s\":%.9f}",
               pixels, (unsigned long)ns, pixels * 1000.0 / ns);
    }
    puts("");
    return 0;
}
