// libcbor 0.15.2. The workload key domain is integers, byte strings and text.
#include <cbor.h>
#include <inttypes.h>
#include <math.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

typedef cbor_item_t Item;
typedef struct { size_t n; unsigned char *p; } Doc;
enum { DOCS = 2048, DEPTH = 48 };

static void require(bool ok, const char *why) {
    if (!ok) {
        fprintf(stderr, "libcbor peer: %s\n", why);
        exit(1);
    }
}

static FILE *open_pack(const char *name) {
    FILE *f = fopen(name, "rb");
    unsigned char magic[4];
    require(f && fread(magic, 1, 4, f) == 4 && !memcmp(magic, "CBR1", 4), "pack header");
    return f;
}

static bool read_doc(FILE *f, Doc *doc) {
    unsigned char h[4];
    size_t n = fread(h, 1, 4, f);
    if (!n && feof(f)) return false;
    require(n == 4, "truncated length");
    doc->n = h[0] | h[1] << 8 | h[2] << 16 | (uint32_t)h[3] << 24;
    doc->p = malloc(doc->n + 1);
    require(doc->p && fread(doc->p, 1, doc->n, f) == doc->n, "truncated document");
    return true;
}

static int order(uint64_t a, uint64_t b) { return (a > b) - (a < b); }

// For scalar keys, lexical comparison of preferred encodings is comparison
// by major type, then unsigned argument (or length), then payload.
static int key_order(Item *a, Item *b) {
    int major = order(cbor_typeof(a), cbor_typeof(b));
    if (major) return major;
    if (cbor_is_int(a)) return order(cbor_get_int(a), cbor_get_int(b));
    bool text = cbor_isa_string(a);
    require(text || cbor_isa_bytestring(a), "unsupported key type");
    size_t an = text ? cbor_string_length(a) : cbor_bytestring_length(a);
    size_t bn = text ? cbor_string_length(b) : cbor_bytestring_length(b);
    if (an != bn || !an) return order(an, bn);
    return text ? memcmp(cbor_string_handle(a), cbor_string_handle(b), an)
                : memcmp(cbor_bytestring_handle(a), cbor_bytestring_handle(b), an);
}

// cbor_load preserves duplicate keys and records invalid UTF-8 with zero
// codepoints. Enforce the consumer's policy before returning a decoded item.
static bool valid(Item *v, size_t depth) {
    if (depth > DEPTH) return false;
    switch (cbor_typeof(v)) {
    case CBOR_TYPE_STRING:
        if (cbor_string_is_definite(v))
            return !cbor_string_length(v) || cbor_string_codepoint_count(v);
        for (size_t i = 0; i < cbor_string_chunk_count(v); i++)
            if (!valid(cbor_string_chunks_handle(v)[i], depth)) return false;
        break;
    case CBOR_TYPE_ARRAY:
        for (size_t i = 0; i < cbor_array_size(v); i++)
            if (!valid(cbor_array_handle(v)[i], depth + 1)) return false;
        break;
    case CBOR_TYPE_MAP: {
        struct cbor_pair *pairs = cbor_map_handle(v);
        bool ordered = true;
        for (size_t i = 0; i < cbor_map_size(v); i++) {
            if (!valid(pairs[i].key, depth + 1) || !valid(pairs[i].value, depth + 1))
                return false;
            if (i && ordered) ordered = key_order(pairs[i-1].key, pairs[i].key) < 0;
            if (!ordered)
                for (size_t j = 0; j < i; j++)
                    if (!key_order(pairs[j].key, pairs[i].key)) return false;
        }
        break;
    }
    case CBOR_TYPE_TAG: {
        Item *child = cbor_tag_item(v);
        bool ok = valid(child, depth + 1);
        cbor_decref(&child);
        return ok;
    }
    default: break;
    }
    return true;
}

static Item *load(Doc d) {
    struct cbor_load_result r;
    Item *item = cbor_load(d.p, d.n, &r);
    require(r.error.code != CBOR_ERR_MEMERROR, "allocation failed");
    if (item && (r.read != d.n || !valid(item, 0))) {
        cbor_decref(&item);
        return NULL;
    }
    return item;
}

static void write_bytes(const void *p, size_t n) {
    if (n) require(fwrite(p, 1, n, stdout) == n, "write failed");
}

static void word(uint64_t x) {
    unsigned char be[8];
    for (int i = 7; i >= 0; i--, x >>= 8) be[i] = (unsigned char)x;
    write_bytes(be, 8);
}

// Emit the original pair order, then prepare the definite tree for encoding.
static void trace(Item *v) {
    if (cbor_is_float(v)) {
        double f = cbor_float_get_float(v);
        uint64_t bits;
        memcpy(&bits, &f, sizeof bits);
        putchar(7 + cbor_float_get_width(v));
        word(bits);
        return;
    }
    putchar(cbor_typeof(v));
    switch (cbor_typeof(v)) {
    case CBOR_TYPE_UINT:
    case CBOR_TYPE_NEGINT: word(cbor_get_int(v)); break;
    case CBOR_TYPE_BYTESTRING:
        word(cbor_bytestring_length(v));
        write_bytes(cbor_bytestring_handle(v), cbor_bytestring_length(v));
        break;
    case CBOR_TYPE_STRING:
        word(cbor_string_length(v));
        write_bytes(cbor_string_handle(v), cbor_string_length(v));
        break;
    case CBOR_TYPE_ARRAY:
        word(cbor_array_size(v));
        for (size_t i = 0; i < cbor_array_size(v); i++) trace(cbor_array_handle(v)[i]);
        break;
    case CBOR_TYPE_MAP: {
        struct cbor_pair *pairs = cbor_map_handle(v);
        word(cbor_map_size(v));
        for (size_t i = 0; i < cbor_map_size(v); i++) {
            trace(pairs[i].key);
            trace(pairs[i].value);
        }
        for (size_t i = 1; i < cbor_map_size(v); i++) {
            struct cbor_pair p = pairs[i];
            size_t j = i;
            while (j && key_order(pairs[j-1].key, p.key) > 0) {
                pairs[j] = pairs[j-1];
                --j;
            }
            pairs[j] = p;
        }
        break;
    }
    case CBOR_TYPE_TAG: {
        word(cbor_tag_value(v));
        Item *child = cbor_tag_item(v);
        trace(child);
        cbor_decref(&child);
        break;
    }
    case CBOR_TYPE_FLOAT_CTRL: word(cbor_ctrl_value(v)); break;
    }
}

static size_t encode(Item *item, bool emit) {
    size_t n = cbor_serialized_size(item);
    unsigned char *buf = malloc(n);
    require(n && buf && cbor_serialize(item, buf, n) == n, "serialization failed");
    if (emit) {
        word(n);
        write_bytes(buf, n);
    }
    free(buf);
    return n;
}

static void check_pack(const char *name, bool vectors) {
    FILE *f = open_pack(name);
    Doc doc;
    while (read_doc(f, &doc)) {
        Item *item = load(doc);
        putchar(item != NULL);
        if (item) {
            if (vectors) {
                Item *definite = cbor_copy_definite(item);
                require(definite, "definite conversion failed");
                cbor_decref(&item);
                item = definite;
            }
            trace(item);
            // The only nonpreferred float widths in Appendix A are the
            // standalone infinities and quiet NaNs. libcbor preserves widths.
            if (cbor_is_float(item) && !isfinite(cbor_float_get_float(item))) {
                Item *half = cbor_build_float2((float)cbor_float_get_float(item));
                require(half, "float conversion failed");
                cbor_decref(&item);
                item = half;
            }
            encode(item, true);
            cbor_decref(&item);
        }
        free(doc.p);
    }
    fclose(f);
}

static uint64_t now(void) {
    struct timespec t;
    require(!clock_gettime(CLOCK_MONOTONIC, &t), "clock");
    return t.tv_sec * UINT64_C(1000000000) + t.tv_nsec;
}

static void toggle(char **fifo, const char *command) {
    if (!fifo) return;
    FILE *ctl = fopen(fifo[0], "w");
    require(ctl && fputs(command, ctl) >= 0 && !fclose(ctl), "perf control");
    FILE *ack = fopen(fifo[1], "r");
    char buf[5];
    require(ack && fread(buf, 1, 5, ack) == 5 && !memcmp(buf, "ack\n", 5), "perf ack");
    fclose(ack);
}

static void run(const char *mode, char **fifo) {
    Doc docs[DOCS];
    Item *trees[DOCS];
    size_t bytes = 0, checksum = 0;
    bool encoding = !strcmp(mode, "encode"), decoding = !strcmp(mode, "decode");
    require(encoding || decoding || !strcmp(mode, "well_formed"), "mode");
    FILE *f = open_pack("corpus.bin");
    for (size_t i = 0; i < DOCS; ++i) {
        require(read_doc(f, &docs[i]), "missing document");
        bytes += docs[i].n;
        if (encoding) {
            trees[i] = load(docs[i]);
            require(trees[i], "prebuild failed");
        }
    }
    require(fgetc(f) == EOF && feof(f), "extra documents");
    fclose(f);
    toggle(fifo, "enable\n");
    uint64_t start = now();
    for (size_t i = 0; i < DOCS; ++i) {
        if (encoding) {
            checksum += encode(trees[i], false);
        } else {
            trees[i] = load(docs[i]);
            require(trees[i], "unexpected refusal");
            checksum += decoding ? cbor_map_size(trees[i]) : 1;
            cbor_decref(&trees[i]);
        }
    }
    if (encoding) {
        for (size_t i = 0; i < DOCS; ++i) cbor_decref(&trees[i]);
    }
    uint64_t elapsed = now() - start;
    toggle(fifo, "disable\n");
    for (size_t i = 0; i < DOCS; ++i) free(docs[i].p);
    printf("{\"kernel_ns\":%" PRIu64 ",\"docs\":%d,\"bytes\":%zu,\"checksum\":%zu}\n",
           elapsed, DOCS, bytes, checksum);
}

int main(int argc, char **argv) {
    if (argc == 2 && !strcmp(argv[1], "check")) {
        check_pack("corpus.bin", false);
        check_pack("vectors.bin", true);
        return fflush(stdout) || ferror(stdout);
    }
    require((argc == 4 || argc == 7) && !strcmp(argv[1], "run"), "run MODE DIR [--perf-fifo CTL ACK]");
    char **fifo = NULL;
    if (argc == 7) {
        require(!strcmp(argv[4], "--perf-fifo"), "expected --perf-fifo");
        if (!access(argv[5], F_OK) && !access(argv[6], F_OK)) fifo = argv + 5;
    }
    require(!chdir(argv[3]), "corpus directory");
    run(argv[2], fifo);
    return 0;
}
