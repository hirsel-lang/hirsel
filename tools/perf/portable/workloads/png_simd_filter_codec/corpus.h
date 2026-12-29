#define SEED UINT64_C(0x504e4731)

typedef struct { uint32_t w, h; int color, depth, interlace, filter; } Spec;
static const Spec specs[IMAGES] = {
    {1920,1080, PNG_COLOR_TYPE_RGBA,8,0,0}, {320,180, PNG_COLOR_TYPE_RGBA,8,0,1},
    {1920,1080, PNG_COLOR_TYPE_RGB, 8,0,2}, {320,180, PNG_COLOR_TYPE_RGB, 8,0,3},
    {1280,720, PNG_COLOR_TYPE_RGBA,8,0,4}, {1280,720, PNG_COLOR_TYPE_RGBA,8,0,0},
    {512,288, PNG_COLOR_TYPE_RGBA,8,0,1}, {512,288, PNG_COLOR_TYPE_RGBA,8,0,2},
    {256,256, PNG_COLOR_TYPE_PALETTE,8,0,3}, {320,240, PNG_COLOR_TYPE_PALETTE,8,0,4},
    {512,384, PNG_COLOR_TYPE_PALETTE,8,0,0}, {640,360, PNG_COLOR_TYPE_PALETTE,8,0,1},
    {640,480, PNG_COLOR_TYPE_GRAY,16,0,2}, {640,480, PNG_COLOR_TYPE_GRAY,16,0,3},
    {800,600, PNG_COLOR_TYPE_GRAY,16,0,4}, {320,200, PNG_COLOR_TYPE_GRAY_ALPHA,16,0,0},
    {640,480, PNG_COLOR_TYPE_RGB,16,0,1}, {480,320, PNG_COLOR_TYPE_RGB,16,0,2},
    {320,240, PNG_COLOR_TYPE_RGBA,8,0,3}, {257,193, PNG_COLOR_TYPE_RGBA,8,0,4},
    {513,257, PNG_COLOR_TYPE_RGBA,8,1,0}, {641,479, PNG_COLOR_TYPE_RGB,8,1,1},
    {257,257, PNG_COLOR_TYPE_PALETTE,8,1,2}, {511,383, PNG_COLOR_TYPE_GRAY,8,1,4},
};

static uint64_t splitmix64(uint64_t *state) {
    uint64_t z = (*state += UINT64_C(0x9e3779b97f4a7c15));
    z = (z ^ (z >> 30)) * UINT64_C(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)) * UINT64_C(0x94d049bb133111eb);
    return z ^ (z >> 31);
}

static void generate_image(unsigned i, uint64_t *seed) {
    Spec s = specs[i];
    png_structp p = png_create_write_struct(PNG_LIBPNG_VER_STRING, NULL, NULL, NULL);
    CHECK(p);
    png_infop info = png_create_info_struct(p);
    CHECK(info);
    char path[40];
    snprintf(path, sizeof path, "png%u", i);
    FILE *f = fopen(path, "wb");
    CHECK(f);
    png_init_io(p, f);
    png_set_IHDR(p, info, s.w, s.h, s.depth, s.color, s.interlace, 0, 0);
    png_color palette[256];
    Byte8 alpha[256];
    if (s.color == PNG_COLOR_TYPE_PALETTE) {
        for (unsigned j = 0; j < 256; ++j) {
            palette[j] = (png_color){j, 73*j + 19, 151*j + 7};
            alpha[j] = j % 11 ? 255 : (j % 3) * 64;
        }
        png_set_PLTE(p, info, palette, 256);
        png_set_tRNS(p, info, alpha, 256, NULL);
    }
    const int filters[] = {PNG_FILTER_NONE, PNG_FILTER_SUB, PNG_FILTER_UP,
                           PNG_FILTER_AVG, PNG_FILTER_PAETH};
    png_set_filter(p, 0, filters[s.filter]);
    png_set_compression_level(p, 6);
    size_t stride = s.w * png_get_channels(p, info) * s.depth / 8;
    Byte8 *raw = allocate(stride * s.h);
    size_t len = 4 * s.w * s.h;
    Byte8 *rgba = allocate(len);
    for (unsigned y = 0; y < s.h; ++y) {
        Byte8 *q = raw + y * stride;
        for (unsigned x = 0; x < s.w; ++x) {
            uint64_t noise = splitmix64(seed);
            Byte8 *v = rgba + 4 * (y * s.w + x);
            unsigned u = 224 * x / s.w, t = 224 * y / s.h;
            v[0] = u + (noise & 15);
            v[1] = t + ((noise >> 8) & 15);
            v[2] = (u + t) / 2 + ((noise >> 16) & 31);
            v[3] = 255;
            if (i >= 4 && i < 8) {
                unsigned dx = x % 160, dy = y % 48;
                unsigned edge = dx < 3 || dy < 3 || dx >= 157 || dy >= 45;
                unsigned ink = dy > 16 && dy < 28 && dx > 14 && dx < 120 && dx % 6 < 4;
                v[0] = ink ? 18 : (edge ? 43 : 245);
                v[1] = ink ? 28 : (edge ? 87 : 232);
                v[2] = ink ? 40 : (edge ? 176 : 218 + (x / 160 + y / 48) % 32);
                v[3] = edge ? (dx + dy) * 17 : 255;
            } else if (s.color == PNG_COLOR_TYPE_RGBA) {
                v[3] = (u + t + (noise >> 48)) & 255;
            }
            if (s.color == PNG_COLOR_TYPE_PALETTE) {
                Byte8 k = (x / 6) ^ (13 * (y / 5)) ^ (i * 3);
                *q++ = k;
                v[0] = palette[k].red;
                v[1] = palette[k].green;
                v[2] = palette[k].blue;
                v[3] = alpha[k];
            } else if (s.color == PNG_COLOR_TYPE_GRAY || s.color == PNG_COLOR_TYPE_GRAY_ALPHA) {
                v[0] = v[1] = v[2];
                *q++ = v[0];
                if (s.depth == 16) *q++ = noise >> 24;
                if (s.color == PNG_COLOR_TYPE_GRAY_ALPHA) {
                    *q++ = v[3] = noise >> 32;
                    *q++ = noise >> 40;
                }
            } else {
                for (int k = 0; k < (s.color == PNG_COLOR_TYPE_RGBA ? 4 : 3); ++k) {
                    *q++ = v[k];
                    if (s.depth == 16) *q++ = noise >> (24 + k * 8);
                }
            }
        }
        CHECK(q == raw + (y + 1) * stride);
    }
    png_bytepp rows = pointers(raw, stride, s.h);
    png_set_rows(p, info, rows);
    png_write_png(p, info, PNG_TRANSFORM_IDENTITY, NULL);
    png_destroy_write_struct(&p, &info);
    CHECK(!fclose(f));
    save("rgba", i, (Bytes){rgba, len});
    free(rows);
    free(raw);
    free(rgba);
}

static void chunk(Byte8 *dest, const char *name, const Byte8 *src, unsigned len) {
    png_save_uint_32(dest, len);
    memcpy(dest + 4, name, 4);
    if (len) memcpy(dest + 8, src, len);
    png_save_uint_32(dest + 8 + len, crc32(0, dest + 4, len + 4));
}

static void controls(void) {
    for (unsigned i = 0; i < 8; ++i) {
        Bytes png = read_file("png", 8 + i);
        png.data[i] ^= 1;
        save("bad", i, png);
        png.data[i] ^= 1;
        size_t at = 8;
        while (memcmp(png.data + at + 4, "IDAT", 4))
            at += 12 + png_get_uint_32(png.data + at);
        size_t end = at + 8 + png_get_uint_32(png.data + at);
        png.data[end] ^= 1u << i;
        save("bad", 8 + i, png);
        save("bad", 16 + i, (Bytes){png.data, end - 1 - i});
        free(png.data);
    }
    for (unsigned i = 0; i < 4; ++i) {
        Byte8 png[128] = {137,80,78,71,13,10,26,10};
        Byte8 ihdr[13] = {0,0,0,1,0,0,0,1,8,6,0,0,0};
        Byte8 scan[5] = {5 + i, 0, 1, 2, 255}, compressed[64];
        uLongf size = sizeof compressed;
        CHECK(compress2(compressed, &size, scan, sizeof scan, 6) == Z_OK);
        chunk(png + 8, "IHDR", ihdr, 13);
        chunk(png + 33, "IDAT", compressed, size);
        chunk(png + 45 + size, "IEND", NULL, 0);
        save("bad", 24 + i, (Bytes){png, 57 + size});

        unsigned w = 2049 + i, h = 2048;
        Byte8 *zeros = calloc(w * h, 4);
        CHECK(zeros);
        Bytes big = encode((Image){w, h, {zeros, w * h * 4}}, PNG_FILTER_PAETH);
        Decoded ok = {0};
        CHECK(decode(big, &ok, w * h));
        free(ok.image.pixels.data);
        save("bad", 28 + i, big);
        free(zeros);
        free(big.data);
    }
    for (unsigned i = 0; i < BAD; ++i) {
        index_now = i;
        Bytes png = read_file("bad", i);
        Decoded got = {0};
        CHECK(!decode(png, &got, LIMIT));
        free(png.data);
    }
}
