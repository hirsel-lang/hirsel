#include "../../netload/net.h"

enum { MOST = 131072 };

typedef struct {
    unsigned char *data;
    size_t len;
} Buf;

static uint32_t turn(uint32_t x, int n) {
    return x << n | x >> (32 - n);
}

/* SHA-1 of at most 119 bytes, as FIPS 180-4 defines it. */
static void sha1(const char *text, size_t n, unsigned char out[20]) {
    uint32_t h[5] = {0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0};
    unsigned char block[128] = {0};
    size_t size = n < 56 ? 64 : 128;
    CHECK(n < 120);
    memcpy(block, text, n);
    block[n] = 0x80;
    block[size - 2] = n * 8 >> 8;
    block[size - 1] = n * 8;
    for (size_t at = 0; at < size; at += 64) {
        uint32_t w[80], a = h[0], b = h[1], c = h[2], d = h[3], e = h[4];
        for (int i = 0; i < 16; ++i) {
            const unsigned char *p = block + at + 4 * i;
            w[i] = (uint32_t)p[0] << 24 | p[1] << 16 | p[2] << 8 | p[3];
        }
        for (int i = 16; i < 80; ++i) w[i] = turn(w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16], 1);
        for (int i = 0; i < 80; ++i) {
            uint32_t f = i < 20   ? (b & c) | (~b & d)
                         : i < 40 ? b ^ c ^ d
                         : i < 60 ? (b & c) | (b & d) | (c & d)
                                  : b ^ c ^ d;
            uint32_t k = i < 20 ? 0x5a827999 : i < 40 ? 0x6ed9eba1 : i < 60 ? 0x8f1bbcdc : 0xca62c1d6;
            uint32_t t = turn(a, 5) + f + e + k + w[i];
            e = d, d = c, c = turn(b, 30), b = a, a = t;
        }
        h[0] += a, h[1] += b, h[2] += c, h[3] += d, h[4] += e;
    }
    for (int i = 0; i < 20; ++i) out[i] = h[i / 4] >> (24 - i % 4 * 8);
}

static void base64(const unsigned char in[20], char out[29]) {
    static const char set[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    for (int i = 0; i < 7; ++i) {
        uint32_t v = in[3 * i] << 16 | in[3 * i + 1] << 8 | (i < 6 ? in[3 * i + 2] : 0);
        for (int j = 0; j < 4; ++j) out[4 * i + j] = set[v >> (18 - 6 * j) & 63];
    }
    memcpy(out + 27, "=", 2);
}

/* Accepts one client and leaves what it sent after its request in `extra`. */
static int upgrade(int listener, Buf *extra) {
    static const char name[] = "\r\nSec-WebSocket-Key: ";
    char head[4097], line[96], accept[29], reply[256];
    unsigned char hash[20];
    size_t n = 0;
    char *end = NULL;
    int fd = accept4(listener, NULL, NULL, SOCK_CLOEXEC);
    CHECK(fd >= 0);
    nodelay(fd);
    while (!end) {
        ssize_t got = recv(fd, head + n, sizeof head - 1 - n, 0);
        CHECK(got > 0);
        head[n += got] = 0;
        end = strstr(head, "\r\n\r\n");
    }
    char *key = strcasestr(head, name);
    CHECK(!strncmp(head, "GET ", 4) && key && strcasestr(head, "\r\nUpgrade: websocket\r\n") &&
          strcasestr(head, "\r\nSec-WebSocket-Version: 13\r\n") &&
          strcasestr(head, "\r\nSec-WebSocket-Protocol: hirsel.17\r\n"));
    key += sizeof name - 1;
    int size = snprintf(line, sizeof line, "%.*s258EAFA5-E914-47DA-95CA-C5AB0DC85B11",
                        (int)strcspn(key, "\r"), key);
    CHECK(size < (int)sizeof line);
    sha1(line, size, hash);
    base64(hash, accept);
    size = snprintf(reply, sizeof reply,
                    "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                    "Sec-WebSocket-Accept: %s\r\nSec-WebSocket-Protocol: hirsel.17\r\n\r\n",
                    accept);
    send_all(fd, reply, size);
    extra->len = head + n - (end + 4);
    memcpy(extra->data, end + 4, extra->len);
    return fd;
}

static size_t frame(unsigned char *out, int op, const unsigned char *data, size_t n) {
    size_t at = 0;
    out[at++] = 0x80 | op;
    if (n < 126) {
        out[at++] = n;
    } else if (n < 65536) {
        out[at++] = 126;
        out[at++] = n >> 8;
        out[at++] = n;
    } else {
        out[at++] = 127;
        for (int i = 7; i >= 0; --i) out[at++] = (u64)n >> 8 * i;
    }
    memcpy(out + at, data, n);
    return at + n;
}

static void unmask(unsigned char *data, size_t n, const unsigned char key[4]) {
    uint32_t word;
    u64 wide;
    size_t i = 0;
    memcpy(&word, key, 4);
    wide = (u64)word << 32 | word;
    for (; i + 8 <= n; i += 8) {
        u64 v;
        memcpy(&v, data + i, 8);
        v ^= wide;
        memcpy(data + i, &v, 8);
    }
    for (; i < n; ++i) data[i] ^= key[i % 4];
}

int main(int argc, char **argv) {
    CHECK(argc == 4);
    char *load[] = {argv[1], NULL, argv[2], argv[3], NULL};
    static unsigned char input[2 * MOST], whole[MOST], wire[MOST + 16];
    Buf in = {input, 0};
    int listener, count = atoi(argv[2]), opcode = 0;
    many_files();
    int pipe = start_load(load, bound(SOCK_STREAM, 0, &listener));
    int *fds = calloc(count + 1, sizeof *fds);
    CHECK(fds);
    for (int i = 0; i <= count; ++i) fds[i] = upgrade(listener, &in);
    int publisher = fds[count];
    size_t assembled = 0;
    for (;;) {
        size_t at = 0;
        while (in.len - at >= 2) {
            unsigned char *p = in.data + at;
            int op = p[0] & 15, last = p[0] >> 7;
            size_t n = p[1] & 127, head = 6;
            CHECK(!(p[0] & 0x70) && p[1] >> 7);
            if (n == 126) {
                if (in.len - at < 4) break;
                n = p[2] << 8 | p[3];
                head = 8;
            } else if (n == 127) {
                if (in.len - at < 10) break;
                n = 0;
                for (int i = 2; i < 10; ++i) n = n << 8 | p[i];
                head = 14;
            }
            CHECK(n <= MOST);
            if (in.len - at < head + n) break;
            unsigned char *data = p + head;
            unmask(data, n, data - 4);
            at += head + n;
            if (op >= 8) {
                CHECK(last && n < 126);
                if (op == 9) send_all(publisher, wire, frame(wire, 10, data, n));
                if (op != 8) continue;
                n = frame(wire, 8, data, n < 2 ? 0 : 2);
                for (int i = count; i >= 0; --i) {
                    send_all(fds[i], wire, n);
                    close(fds[i]);
                }
                return finish_load(pipe);
            }
            CHECK((op != 0) == (opcode == 0) && op <= 2 && assembled + n <= MOST);
            if (op) opcode = op;
            memcpy(whole + assembled, data, n);
            assembled += n;
            if (!last) continue;
            n = frame(wire, opcode, whole, assembled);
            for (int i = 0; i < count; ++i) send_all(fds[i], wire, n);
            opcode = 0;
            assembled = 0;
        }
        memmove(in.data, in.data + at, in.len -= at);
        ssize_t got = recv(publisher, in.data + in.len, 8192, 0);
        CHECK(got > 0 && in.len + got <= sizeof input - 8192);
        in.len += got;
    }
}
