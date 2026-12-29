#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { vertices = 2016, changes = vertices/32, keys = 16 };
static uint64_t state = 0x474c5446;
static uint64_t draw(void) {
    uint64_t z = (state += UINT64_C(0x9e3779b97f4a7c15));
    z = (z ^ (z >> 30)) * UINT64_C(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)) * UINT64_C(0x94d049bb133111eb);
    return z ^ (z >> 31);
}

static unsigned char bin[300000], glb[340000];
static char json[32000];
static unsigned size, used, views, offsets[16];
static void put(uint32_t x, unsigned bytes) {
    if (size + bytes > sizeof bin) abort();
    memcpy(bin + size, &x, bytes);
    size += bytes;
}
static void real(float f) {
    uint32_t bits;
    memcpy(&bits, &f, 4);
    put(bits, 4);
}
static void add(const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    int len = vsnprintf(json + used, sizeof json - used, fmt, ap);
    va_end(ap);
    if (len < 0 || (unsigned)len >= sizeof json - used) abort();
    used += len;
}
static void view(unsigned stride) {
    if (views >= 15) abort();
    add("%s{\"buffer\":0,\"byteOffset\":%u,\"byteLength\":%u", views ? "," : "",
        offsets[views], size - offsets[views]);
    if (stride) add(",\"byteStride\":%u", stride);
    add("}");
    while (size % 4) put(0, 1);
    offsets[++views] = size;
}
static void primitive(unsigned width, unsigned depth) {
    unsigned max = width == 1 ? 255 : 65535;
    for (unsigned v = 0; v < vertices; ++v) {
        for (int j = 0; j < 3; ++j)
            real(v == 0 ? -1 : v == 1 ? 1 : (int)(draw()%2049)/1024.f - 1);
        real(0); real(0); real(1);
        real(1); real(0); real(0); real((draw()&1) ? 1 : -1);
        real((draw()&255)/256.f); real((draw()&255)/256.f);
        unsigned joint = draw()%depth;
        for (int j = 0; j < 4; ++j) put((joint+j)%depth, width);
        unsigned w = draw()%(max+1);
        put(w, width); put(max-w, width); put(0, width); put(0, width);
    }
    view(48 + 8*width);
    unsigned start = draw()%vertices;
    for (unsigned i = 0; i < vertices; i++) put((i+start)%vertices, 2);
    view(0);
    for (unsigned i = 0; i < changes; i++) put(32*i+(draw()&31), 2);
    view(0);
    for (unsigned i = 0; i < changes; i++) {
        real(0); real(i ? (draw()&255)/256.f : 1); real(0);
    }
    view(0);
}
static void attributes(unsigned base, unsigned width) {
    const unsigned offsets[] = {0, 12, 24, 40, 48, 48+4*width};
    const char *shape[] = {"VEC3","VEC3","VEC4","VEC2","VEC4","VEC4"};
    for (unsigned a = 0; a < 6; a++) {
        add("{\"bufferView\":%u,\"byteOffset\":%u,\"componentType\":%u,"
            "\"count\":%u,\"type\":\"%s\"%s},", base, offsets[a],
            a < 4 ? 5126 : width == 1 ? 5121 : 5123, vertices, shape[a],
            a == 5 ? ",\"normalized\":true" : a == 0 ? ",\"min\":[-1,-1,-1],\"max\":[1,1,1]" : "");
    }
    add("{\"bufferView\":%u,\"componentType\":5123,\"count\":%u,\"type\":\"SCALAR\"},"
        "{\"componentType\":5126,\"count\":%u,\"type\":\"VEC3\",\"min\":[0,0,0],"
        "\"max\":[0,1,0],\"sparse\":{\"count\":%u,\"indices\":{\"bufferView\":%u,"
        "\"componentType\":5123},\"values\":{\"bufferView\":%u}}},",
        base+1, vertices, vertices, changes, base+2, base+3);
}
static void scene(unsigned id) {
    size = used = views = 0;
    unsigned depth = 8 + id%17;
    add("{\"asset\":{\"version\":\"2.0\"},\"scene\":0,\"scenes\":[{\"nodes\":[0,%u]}],"
        "\"nodes\":[", depth);
    for (unsigned i = 0; i < depth; i++) {
        add("{\"name\":\"joint%u\",", i);
        if (i+1 < depth) add("\"children\":[%u],", i+1);
        if (i%3 == 2)
            add("\"matrix\":[1,0,0,0,0,2,0,0,0,0,1,0,%u,0.5,-1,1]", i);
        else
            add("\"translation\":[%u,0.5,-1],\"rotation\":[0,0,0,1],\"scale\":[1,1,1]", i);
        add("},");
    }
    add("{\"name\":\"body%u\",\"mesh\":0,\"skin\":0}],"
        "\"meshes\":[{\"name\":\"body\",\"weights\":[0.25],\"primitives\":[", id);
    for (unsigned i = 0; i <= 8; i+=8)
        add("%s{\"attributes\":{\"POSITION\":%u,\"NORMAL\":%u,\"TANGENT\":%u,"
            "\"TEXCOORD_0\":%u,\"JOINTS_0\":%u,\"WEIGHTS_0\":%u},\"indices\":%u,"
            "\"targets\":[{\"POSITION\":%u}]}", i ? "," : "", i,i+1,i+2,i+3,i+4,i+5,i+6,i+7);
    add("]}],\"skins\":[{\"name\":\"rig\",\"joints\":[");
    for (unsigned i = 0; i < depth; i++) add("%s%u", i ? "," : "", i);
    add("],\"inverseBindMatrices\":16}],\"animations\":[{\"name\":\"walk\","
        "\"channels\":[{\"sampler\":0,\"target\":{\"node\":0,\"path\":\"translation\"}},"
        "{\"sampler\":1,\"target\":{\"node\":1,\"path\":\"scale\"}}],"
        "\"samplers\":[{\"input\":17,\"output\":18,\"interpolation\":\"LINEAR\"},"
        "{\"input\":19,\"output\":20,\"interpolation\":\"STEP\"}]}],\"bufferViews\":[");
    primitive(1, depth);
    primitive(2, depth);
    for (unsigned i = 0; i < depth; ++i)
        for (unsigned j = 0; j < 16; ++j) real(j%5 == 0 ? 1 : j == 12 ? -(int)i : 0);
    view(0);
    for (unsigned ch = 0; ch < 2; ch++) {
        for (int i = 0; i < keys; ++i) real(i*0.25f);
        view(0);
        for (int i = 0; i < keys; ++i) {
            real(ch ? 1+i*0.5f : i); real(ch ? 1 : 0); real(ch ? 1 : -1);
        }
        view(0);
    }
    add("],\"buffers\":[{\"byteLength\":%u}],\"accessors\":[", size);
    attributes(0, 1);
    attributes(4, 2);
    add("{\"bufferView\":8,\"componentType\":5126,\"count\":%u,\"type\":\"MAT4\"}", depth);
    for (unsigned i = 9; i < 13; i+=2)
        add(",{\"bufferView\":%u,\"componentType\":5126,\"count\":%d,\"type\":\"SCALAR\","
            "\"min\":[0],\"max\":[3.75]},{\"bufferView\":%u,\"componentType\":5126,"
            "\"count\":%d,\"type\":\"VEC3\"}", i,keys,i+1,keys);
    add("]}");
    while (used%4) add(" ");
}
static unsigned frame(void) {
    unsigned total = 28+used+size;
    uint32_t header[] = {0x46546c67,2,total,used,0x4e4f534a};
    memcpy(glb, header, 20);
    memcpy(glb+20, json, used);
    memcpy(glb+20+used, &size, 4);
    memcpy(glb+24+used, "BIN\0", 4);
    memcpy(glb+28+used, bin, size);
    return total;
}
static void emit(FILE *out, unsigned n) {
    if (fwrite(&n,4,1,out)!=1 || fwrite(glb,1,n,out)!=n) abort();
}
static void edit(const char *before, const char *after) {
    char *p = strstr(json, before);
    if (!p || strlen(before)!=strlen(after)) abort();
    memcpy(glb+20+(p-json), after, strlen(after));
}
static FILE *open_out(const char *name) {
    FILE *f = fopen(name,"wb");
    if (!f) abort();
    return f;
}
int main(void) {
    FILE *good = open_out("scenes.bin"), *bad = open_out("reject.bin"), *extra = open_out("strict.bin");
    for (unsigned id = 0; id < 128; id++) {
        scene(id);
        unsigned n = frame(), data = 28+used;
        emit(good,n);
        switch (id%8) {
        case 0: glb[0] = 'X'; break;
        case 1: glb[4] = 3; break;
        case 2: n = 20+used-4; memcpy(glb+8,&n,4); break;
        case 3: n -= 4; memcpy(glb+8,&n,4); break;
        case 4: edit("\"children\":[1]", "\"children\":[0]"); break;
        case 5: edit("\"byteStride\":56","\"byteStride\":60"); break;
        case 6: edit("\"count\":2016","\"count\":2017"); break;
        case 7: memset(glb+data+offsets[2],255,2); break;
        }
        emit(bad,n);
        if (!id) {
            n = frame();
            edit("\"byteStride\":56","\"byteStride\": 8");
            emit(extra,n);
            frame();
            memcpy(glb+data+offsets[2]+2,glb+data+offsets[2],2);
            emit(extra,n);
        }
    }
    return fclose(good) || fclose(bad) || fclose(extra);
}
