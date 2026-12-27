#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <jpeglib.h>

enum pattern { gradient, detail, grain };

struct image {
    const char *path;
    int width, height, h, v, quality;
    enum pattern pattern;
    int restart, optimize, progressive;
};

static const struct image corpus[] = {
    {"gray-ramp.jpg",    221, 193, 0, 0, 30, gradient, 0, 0, 0},
    {"444-detail.jpg",   227, 203, 1, 1, 91, detail,   0, 0, 0},
    {"422-ramp.jpg",     215, 187, 2, 1, 75, gradient, 0, 0, 0},
    {"420-noise.jpg",    201, 199, 2, 2, 40, grain,    0, 0, 0},
    {"gray-detail.jpg", 1920,1080, 0, 0, 85, detail,   0, 0, 0},
    {"444-noise.jpg",   1920,1080, 1, 1, 94, grain,    0, 0, 0},
    {"422-restart.jpg", 1921,1081, 2, 1, 82, detail,  37, 0, 0},
    {"420-opt.jpg",     1920,1080, 2, 2, 75, detail,   0, 1, 0},
    {"420-ramp.jpg",    1920,1080, 2, 2, 30, gradient, 0, 0, 0},
    {"420-detail.jpg",  1920,1080, 2, 2, 75, detail,   0, 0, 0},
    {"444-scans.jpg",    227, 203, 1, 1, 91, detail,   0, 1, 1},
    {"420-scans.jpg",   1920,1080, 2, 2, 75, detail,   0, 1, 1},
    {"encode-420-detail.rgba", 1920, 1080, 2, 2, 75, detail, 0, 0, 0},
    {"encode-420-ramp.rgba", 1920, 1080, 2, 2, 30, gradient, 0, 0, 0},
    {"encode-420-noise.rgba", 201, 199, 2, 2, 40, grain, 0, 0, 0},
    {"encode-420-edges.rgba", 227, 203, 2, 2, 100, detail, 0, 0, 0},
    {"encode-444-detail.rgba", 227, 203, 1, 1, 91, detail, 0, 0, 0},
    {"encode-444-ramp.rgba", 215, 187, 1, 1, 75, gradient, 0, 0, 0},
    {"encode-444-noise.rgba", 1920, 1080, 1, 1, 94, grain, 0, 0, 0},
    {"encode-444-edges.rgba", 1921, 1081, 1, 1, 82, detail, 0, 0, 0},
    {"encode-gray-ramp.rgba", 221, 193, 0, 0, 30, gradient, 0, 0, 0},
    {"encode-gray-detail.rgba", 1920, 1080, 0, 0, 85, detail, 0, 0, 0},
    {"encode-gray-noise.rgba", 201, 199, 0, 0, 40, grain, 0, 0, 0},
    {"encode-gray-edges.rgba", 227, 203, 0, 0, 100, detail, 0, 0, 0},
};

static void generate_row(const struct image *im, int y, uint32_t *seed,
                         JSAMPLE *pixels, int stride)
{
    int channels = im->h ? 3 : 1;
    for (int x = 0; x < im->width; x++) {
        for (int k = 0; k < channels; k++) {
            int value = ((3-k)*x*255/im->width + k*y*255/im->height) / 3;
            if (im->pattern == detail)
                value = value / 2 + (((x/9 ^ y/7) & 1) * 55)
                      + ((x * (k+1) + y*3 + (x*y >> 6)) & 63);
            if (im->pattern == grain) {
                *seed = 1664525u * *seed + 1013904223u;
                value = *seed >> 24;
            }
            pixels[x*stride + k] = (JSAMPLE)value;
        }
        if (stride == 4) {
            if (channels == 1) pixels[4*x+1] = pixels[4*x+2] = pixels[4*x];
            pixels[4*x+3] = 255;
        }
    }
}

// Raw encoder inputs carry dimensions, quality and the luma sampling factor.
static int raw(const struct image *im, FILE *f)
{
    unsigned char header[] = {
        im->width & 255, im->width >> 8, im->height & 255, im->height >> 8,
        im->quality, im->h
    };
    if (fwrite(header, 1, sizeof(header), f) != sizeof(header)) return 1;
    uint32_t seed = 0xed3a157b;
    JSAMPLE pixels[1921 * 4];
    for (int y = 0; y < im->height; y++) {
        generate_row(im, y, &seed, pixels, 4);
        if (fwrite(pixels, 4, im->width, f) != (size_t)im->width) return 1;
    }
    return fclose(f) != 0;
}

static int generate(const struct image *im)
{
    FILE *f = fopen(im->path, "wb");
    if (!f) return 1;
    if (strstr(im->path, ".rgba")) return raw(im, f);
    struct jpeg_compress_struct c;
    struct jpeg_error_mgr errors;
    c.err = jpeg_std_error(&errors);
    jpeg_create_compress(&c);
    jpeg_stdio_dest(&c, f);
    c.image_width = im->width;
    c.image_height = im->height;
    c.input_components = im->h ? 3 : 1;
    c.in_color_space = im->h ? JCS_RGB : JCS_GRAYSCALE;
    jpeg_set_defaults(&c);
    if (im->h) {
        c.comp_info[0].h_samp_factor = im->h;
        c.comp_info[0].v_samp_factor = im->v;
    }
    jpeg_set_quality(&c, im->quality, TRUE);
    c.dct_method = JDCT_ISLOW;
    c.restart_interval = im->restart;
    c.optimize_coding = im->optimize;
    if (im->progressive) jpeg_simple_progression(&c);
    jpeg_start_compress(&c, TRUE);
    uint32_t seed = 0xed3a157b;
    JSAMPLE pixels[1921 * 3];
    JSAMPROW row = pixels;
    for (int y = 0; y < im->height; y++) {
        generate_row(im, y, &seed, pixels, c.input_components);
        if (jpeg_write_scanlines(&c, &row, 1) != 1) return 1;
    }
    jpeg_finish_compress(&c);
    jpeg_destroy_compress(&c);
    return fclose(f) != 0;
}

int main(void)
{
    for (size_t i = 0; i < sizeof(corpus)/sizeof(*corpus); i++)
        if (generate(&corpus[i])) return 1;
    return 0;
}
