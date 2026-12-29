#include "pngwutil.c"
#include <inttypes.h>
#include <time.h>
#include <unistd.h>

#if PNG_INTEL_SSE_IMPLEMENTATION == 0 || PNG_LIBPNG_VER != 10659
#error Expected libpng 1.6.59 with SSE
#endif

#define CHECK(expr) do { if (!(expr)) { \
    fprintf(stderr, "PNG %u, line %d: %s\n", index_now, __LINE__, #expr); exit(1); \
} } while (0)

enum { IMAGES = 24, BAD = 32, LIMIT = 4194304 };
static unsigned index_now;
typedef unsigned char Byte8;
typedef struct { Byte8 *data; size_t len; } Bytes;
typedef struct { unsigned w, h; Bytes pixels; } Image;
typedef struct { Bytes bytes; size_t pos; } Stream;
typedef struct {
    Image image;
    png_bytepp lines;
} Decoded;

static Byte8 *allocate(size_t n) {
    Byte8 *p = malloc(n);
    CHECK(p);
    return p;
}

static Bytes read_file(const char *prefix, unsigned i) {
    char path[80];
    snprintf(path, sizeof path, "%s%u", prefix, i);
    FILE *f = fopen(path, "rb");
    CHECK(f && !fseek(f, 0, SEEK_END));
    long len = ftell(f);
    CHECK(len > 0 && len <= 67108864 && !fseek(f, 0, SEEK_SET));
    Bytes bytes = {allocate(len), len};
    CHECK(fread(bytes.data, 1, len, f) == (size_t)len && !fclose(f));
    return bytes;
}

static void save(const char *prefix, unsigned i, Bytes bytes) {
    char path[80];
    snprintf(path, sizeof path, "%s%u", prefix, i);
    FILE *f = fopen(path, "wb");
    CHECK(f && fwrite(bytes.data, 1, bytes.len, f) == bytes.len && !fclose(f));
}

static void read_png(png_structp p, png_bytep dest, png_size_t n) {
    Stream *s = png_get_io_ptr(p);
    if (n > s->bytes.len - s->pos) png_error(p, "short input");
    memcpy(dest, s->bytes.data + s->pos, n);
    s->pos += n;
}

static void write_png(png_structp p, png_bytep src, png_size_t n) {
    Stream *s = png_get_io_ptr(p);
    CHECK(n <= s->bytes.len - s->pos);
    memcpy(s->bytes.data + s->pos, src, n);
    s->pos += n;
}

static void refuse(png_structp p, png_const_charp reason) {
    (void)reason;
    png_longjmp(p, 1);
}

static png_bytepp pointers(Byte8 *buf, size_t stride, unsigned h) {
    png_bytepp rows = malloc(h * sizeof(*rows));
    CHECK(rows);
    for (unsigned y = 0; y < h; ++y) rows[y] = buf + y * stride;
    return rows;
}

static int decode(Bytes input, Decoded *output, unsigned limit) {
    Stream s = {input, 0};
    png_structp p = png_create_read_struct(PNG_LIBPNG_VER_STRING, NULL, refuse, NULL);
    CHECK(p);
    png_infop info = png_create_info_struct(p);
    CHECK(info);
    if (setjmp(png_jmpbuf(p))) {
        free(output->lines);
        free(output->image.pixels.data);
        *output = (Decoded){0};
        png_destroy_read_struct(&p, &info, NULL);
        return 0;
    }
    png_set_read_fn(p, &s, read_png);
    png_set_crc_action(p, PNG_CRC_ERROR_QUIT, PNG_CRC_ERROR_QUIT);
    png_read_info(p, info);
    unsigned w = png_get_image_width(p, info), h = png_get_image_height(p, info);
    if ((uint64_t)w * h > limit) png_error(p, "pixel limit");
    int color = png_get_color_type(p, info);
    if (png_get_bit_depth(p, info) == 16) png_set_strip_16(p);
    if (color == PNG_COLOR_TYPE_PALETTE) png_set_palette_to_rgb(p);
    if (png_get_valid(p, info, PNG_INFO_tRNS)) png_set_tRNS_to_alpha(p);
    else if (!(color & PNG_COLOR_MASK_ALPHA)) png_set_filler(p, 255, PNG_FILLER_AFTER);
    if (color == PNG_COLOR_TYPE_GRAY || color == PNG_COLOR_TYPE_GRAY_ALPHA)
        png_set_gray_to_rgb(p);
    png_set_interlace_handling(p);
    png_read_update_info(p, info);
    CHECK(png_get_rowbytes(p, info) == 4 * w);
    size_t n = 4 * w * h;
    output->image = (Image){w, h, {allocate(n), n}};
    output->lines = pointers(output->image.pixels.data, 4 * w, h);
    png_read_image(p, output->lines);
    png_read_end(p, info);
    png_destroy_read_struct(&p, &info, NULL);
    free(output->lines);
    output->lines = NULL;
    return 1;
}

static void check_image(Image a, Image b) {
    CHECK(a.w == b.w && a.h == b.h && a.pixels.len == b.pixels.len);
    CHECK(!memcmp(a.pixels.data, b.pixels.data, a.pixels.len));
}

static void check_stream(Bytes png, Image expected) {
    Decoded got = {0};
    CHECK(decode(png, &got, LIMIT));
    check_image(got.image, expected);
    free(got.image.pixels.data);
}

static Bytes encode(Image source, int filter) {
    png_structp p = png_create_write_struct(PNG_LIBPNG_VER_STRING, NULL, NULL, NULL);
    CHECK(p);
    png_infop info = png_create_info_struct(p);
    CHECK(info);
    size_t cap = compressBound(source.pixels.len + source.h) + 65536;
    Stream s = {{allocate(cap), cap}, 0};
    png_set_write_fn(p, &s, write_png, NULL);
    png_set_IHDR(p, info, source.w, source.h, 8, PNG_COLOR_TYPE_RGBA, 0, 0, 0);
    png_set_filter(p, 0, filter);
    png_set_compression_level(p, 6);
    png_bytepp rows = pointers(source.pixels.data, 4 * source.w, source.h);
    png_set_rows(p, info, rows);
    png_write_png(p, info, PNG_TRANSFORM_IDENTITY, NULL);
    png_destroy_write_struct(&p, &info);
    free(rows);
    return (Bytes){s.bytes.data, s.pos};
}

#include "corpus.h"

typedef struct {
    Image src;
    Bytes png, rows, result;
    Decoded decoded;
    Byte8 *padded;
} Case;

static Case cases[IMAGES];
static Byte8 blank[1920 * 4 + 1];

static void preload(unsigned i) {
    Case *c = &cases[i];
    c->png = read_file("png", i);
    c->src = (Image){specs[i].w, specs[i].h, read_file("rgba", i)};
    CHECK(c->src.pixels.len == 4 * c->src.w * c->src.h);
    c->padded = allocate(c->src.pixels.len + 1);
    memcpy(c->padded + 1, c->src.pixels.data, c->src.pixels.len);
    c->rows.len = c->src.pixels.len + c->src.h;
    c->rows.data = calloc(c->rows.len, 1);
    CHECK(c->rows.data);
}

static void filter_rows(Case *c, int f) {
    png_struct p = {0};
    size_t n = 4 * c->src.w;
    for (unsigned y = 0; y < c->src.h; ++y) {
        p.row_buf = c->padded + n * y;
        p.prev_row = y ? p.row_buf - n : blank;
        p.try_row = c->rows.data + (n + 1) * y;
        switch (f) {
            case 1: png_setup_sub_row_only(&p, 4, n); break;
            case 2: png_setup_up_row_only(&p, n); break;
            case 3: png_setup_avg_row_only(&p, 4, n); break;
            case 4: png_setup_paeth_row_only(&p, 4, n); break;
            default: abort();
        }
    }
}

static void unfilter_rows(Case *c, int f) {
    png_struct p = {0};
    p.pixel_depth = 32;
    size_t n = 4 * c->src.w;
    png_row_info info = {.width=c->src.w, .rowbytes=n, .pixel_depth=32,
                         .channels=4, .bit_depth=8, .color_type=PNG_COLOR_TYPE_RGBA};
    for (unsigned y = 0; y < c->src.h; ++y) {
        Byte8 *row = c->rows.data + (n + 1) * y + 1;
        png_read_filter_row(&p, &info, row, y ? row - (n + 1) : blank, f);
    }
    CHECK(p.read_filter[3] == png_read_filter_row_paeth4_sse2);
}

static void check_rows(Case *c, int f) {
    size_t n = 4 * c->src.w;
    for (unsigned y = 0; y < c->src.h; ++y) {
        const Byte8 *row = c->rows.data + (n + 1) * y;
        CHECK(*row == f && !memcmp(row + 1, c->src.pixels.data + y*n, n));
    }
}

static void oracle(int generate) {
    uint64_t seed = SEED;
    for (unsigned i = 0; i < IMAGES; ++i) {
        index_now = i;
        if (generate) generate_image(i, &seed);
        preload(i);
        Case *c = &cases[i];
        check_stream(c->png, c->src);
        for (int k = 0; k < 2; ++k) {
            Bytes png = generate ? encode(c->src, k ? PNG_ALL_FILTERS : PNG_FILTER_PAETH)
                                 : read_file(k ? "hirsel-a" : "hirsel-p", i);
            check_stream(png, c->src);
            if (generate) save(k ? "peer-a" : "peer-p", i, png);
            free(png.data);
        }
        if (generate) {
            for (int f = 1; f <= 4; ++f) {
                filter_rows(c, f);
                save("rows", f * 100 + i, c->rows);
                unfilter_rows(c, f);
                check_rows(c, f);
            }
        }
    }
    if (generate) controls();
    printf("libpng %s SSE%d zlib %s: 24 exact rasters, 48 %s, %s\n",
           PNG_LIBPNG_VER_STRING, PNG_INTEL_SSE_IMPLEMENTATION, zlibVersion(),
           generate ? "peer encodes" : "Hirsel encodes",
           generate ? "96 row streams and 32 refusals" : "cross-decode OK");
}

static uint64_t now(void) {
    struct timespec t;
    CHECK(!clock_gettime(CLOCK_MONOTONIC, &t));
    return t.tv_sec * UINT64_C(1000000000) + t.tv_nsec;
}

static void toggle(char **fifo, const char *command) {
    if (!fifo) return;
    FILE *ctl = fopen(fifo[0], "w");
    CHECK(ctl && fputs(command, ctl) >= 0 && !fclose(ctl));
    FILE *ack = fopen(fifo[1], "r");
    char response[5];
    CHECK(ack && fread(response, 1, 5, ack) == 5 && !memcmp(response, "ack\n", 5));
    CHECK(!fclose(ack));
}

int main(int argc, char **argv) {
    CHECK(argc >= 2 && !strcmp(zlibVersion(), "1.3.2"));
    if (!strcmp(argv[1], "generate") || !strcmp(argv[1], "verify")) {
        oracle(!strcmp(argv[1], "generate"));
        return 0;
    }
    CHECK((argc == 3 || argc == 6) && !chdir(argv[2]));
    char **fifo = NULL;
    if (argc == 6) {
        CHECK(!strcmp(argv[3], "--perf-fifo"));
        if (!access(argv[4], F_OK) && !access(argv[5], F_OK)) fifo = argv + 4;
    }
    const char *mode = argv[1];
    int decoding = !strcmp(mode, "decode");
    int encoding = !strcmp(mode, "encode-paeth") ? PNG_FILTER_PAETH :
                   !strcmp(mode, "encode-adaptive") ? PNG_ALL_FILTERS : 0;
    int reverse = !strncmp(mode, "unfilter-", 9);
    int f = 0;
    if (!encoding && !decoding) {
        CHECK(reverse || !strncmp(mode, "filter-", 7));
        const char *names[] = {"sub", "up", "average", "paeth"};
        for (int j = 0; j < 4; ++j)
            if (!strcmp(mode + (reverse ? 9 : 7), names[j])) f = j + 1;
        CHECK(f);
    }
    size_t pixels = 0;
    for (unsigned i = 0; i < IMAGES; ++i) {
        preload(i);
        Case *c = &cases[i];
        pixels += c->src.w * c->src.h;
        if (reverse) {
            free(c->rows.data);
            c->rows = read_file("rows", 100*f + i);
            CHECK(c->rows.len == c->src.pixels.len + c->src.h);
        } else if (f) memset(c->rows.data, 255, c->rows.len);
    }
    toggle(fifo, "enable\n");
    uint64_t start = now();
    for (unsigned i = 0; i < IMAGES; ++i) {
        Case *c = &cases[i];
        if (decoding) CHECK(decode(c->png, &c->decoded, LIMIT));
        else if (encoding) c->result = encode(c->src, encoding);
        else if (reverse) unfilter_rows(c, f);
        else filter_rows(c, f);
    }
    uint64_t elapsed = now() - start;
    toggle(fifo, "disable\n");
    uLong digest = 0;
    for (unsigned i = 0; i < IMAGES; ++i) {
        index_now = i;
        Case *c = &cases[i];
        Bytes output;
        if (f) {
            if (reverse) check_rows(c, f);
            else {
                Bytes expected = read_file("rows", 100*f + i);
                CHECK(expected.len == c->rows.len && !memcmp(expected.data, c->rows.data, expected.len));
                free(expected.data);
            }
            output = c->rows;
        } else {
            if (encoding) CHECK(decode(c->result, &c->decoded, LIMIT));
            check_image(c->src, c->decoded.image);
            output = c->decoded.image.pixels;
        }
        digest = crc32(digest, output.data, output.len);
    }
    printf("{\"kernel_ns\":%" PRIu64 ",\"pixels\":%zu,\"crc\":%lu}\n", elapsed, pixels, digest);
    return 0;
}
