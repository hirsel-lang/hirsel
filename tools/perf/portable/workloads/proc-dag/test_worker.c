#include <signal.h>
#include <stdint.h>
#include <unistd.h>

static int write_all(int fd, const uint8_t *buf, size_t n) {
    size_t off = 0;
    while (off < n) {
        ssize_t w = write(fd, buf + off, n - off);
        if (w <= 0) return -1;
        off += (size_t)w;
    }
    return 0;
}

int main(void) {
    uint8_t cmd[4];
    size_t got = 0;
    while (got < sizeof cmd) {
        ssize_t r = read(0, cmd + got, sizeof cmd - got);
        if (r <= 0) return 99;
        got += (size_t)r;
    }
    uint8_t mode = cmd[0];
    uint8_t a = cmd[1];
    uint8_t b = cmd[2];
    uint8_t c = cmd[3];

    if (mode == 1) {
        /* Exit with code `a`, writing marker bytes to stdout and stderr */
        uint8_t out_b = a ^ 0x55;
        uint8_t err_b = a ^ 0xaa;
        if (write_all(1, &out_b, 1) != 0 || write_all(2, &err_b, 1) != 0) return 98;
        return (int)a;
    }
    if (mode == 2) {
        /* Interleaved stdout/stderr separation: `a` chunks of 1024 bytes each */
        uint8_t obuf[1024], ebuf[1024];
        for (unsigned k = 0; k < (unsigned)a; k++) {
            for (size_t i = 0; i < sizeof obuf; i++) {
                obuf[i] = (uint8_t)((k * 31 + i + b) & 0xff);
                ebuf[i] = (uint8_t)((k * 17 + i * 3 + c) & 0xff);
            }
            if (write_all(1, obuf, sizeof obuf) != 0) return 97;
            if (write_all(2, ebuf, sizeof ebuf) != 0) return 96;
        }
        return (int)b;
    }
    if (mode == 3) {
        /* Large (>64 KiB) output: (a*256 + b) KiB on stdout AND same on stderr */
        size_t kib = ((size_t)a << 8) | (size_t)b;
        uint8_t obuf[1024], ebuf[1024];
        for (size_t k = 0; k < kib; k++) {
            for (size_t i = 0; i < 1024; i++) {
                obuf[i] = (uint8_t)((k * 13 + i + 1) & 0xff);
                ebuf[i] = (uint8_t)((k * 29 + i + 7) & 0xff);
            }
            if (write_all(1, obuf, 1024) != 0) return 95;
            if (write_all(2, ebuf, 1024) != 0) return 94;
        }
        return (int)c;
    }
    if (mode == 4) {
        /* Ignore SIGTERM, write ready byte, then block until SIGKILL */
        signal(SIGTERM, SIG_IGN);
        uint8_t ready = a;
        if (write_all(1, &ready, 1) != 0) return 93;
        alarm(10);
        for (;;) pause();
    }
    return 90;
}
