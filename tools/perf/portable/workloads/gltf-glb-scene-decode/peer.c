#define _POSIX_C_SOURCE 200809L
#define CGLTF_IMPLEMENTATION
#include "cgltf.h"
#include <openssl/evp.h>
#include <time.h>
#include <unistd.h>

#define REQUIRE(x) do { if (!(x)) { fprintf(stderr, "line %d: %s\n", __LINE__, #x); exit(1); } } while (0)
enum { count = 128, slots = 21 };
typedef struct { uint32_t length; void *data; } Input;
typedef struct { cgltf_data *doc; void *values[slots]; } Scene;

static void load(const char *file, Input *inputs, int n) {
    FILE *f = fopen(file,"rb");
    REQUIRE(f);
    for (int i = 0; i < n; i++) {
        REQUIRE(fread(&inputs[i].length,4,1,f)==1 && inputs[i].length <= 340000);
        inputs[i].data = malloc(inputs[i].length);
        REQUIRE(inputs[i].data && fread(inputs[i].data,1,inputs[i].length,f)==inputs[i].length);
    }
    REQUIRE(fgetc(f)==EOF && !ferror(f) && !fclose(f));
}

static cgltf_data *parse(Input input) {
    cgltf_options opt = {0};
    cgltf_data *d = NULL;
    if (cgltf_parse(&opt,input.data,input.length,&d) != cgltf_result_success) return NULL;
    if (d->buffers_count != 1 || d->buffers[0].uri || !d->bin ||
        cgltf_load_buffers(&opt,d,NULL) != cgltf_result_success ||
        cgltf_validate(d) != cgltf_result_success) {
        cgltf_free(d);
        return NULL;
    }
    return d;
}

static void unpack(Input input, Scene *s) {
    cgltf_data *d = s->doc = parse(input);
    REQUIRE(d && d->accessors_count == slots);
    for (size_t i = 0; i < d->accessors_count; i++) {
        cgltf_accessor *a = d->accessors+i;
        size_t n = a->count * cgltf_num_components(a->type);
        REQUIRE(n && n <= 100000);
        void *v = s->values[i] = malloc(n*4);
        REQUIRE(v);
        size_t got = a->type == cgltf_type_scalar && a->component_type == cgltf_component_type_r_16u
            ? cgltf_accessor_unpack_indices(a,v,4,n) : cgltf_accessor_unpack_floats(a,v,n);
        REQUIRE(got == n);
    }
}

static uint8_t bytes[512*1024];
static size_t used, accessors, values;
static void emit(const void *src, size_t n) {
    REQUIRE(n <= sizeof bytes - used);
    if (n) memcpy(bytes+used,src,n);
    used += n;
}
static void word(uint32_t n) { emit(&n,4); }
static void name(const char *s) {
    word(s ? strlen(s) : UINT32_MAX);
    if (s) emit(s,strlen(s));
}
static void array(const Scene *s, const cgltf_accessor *a, int joints, int times) {
    size_t i = a - s->doc->accessors;
    size_t n = a->count * cgltf_num_components(a->type);
    REQUIRE(i < slots);
    accessors++;
    values += n;
    word(n);
    const float *f = s->values[i];
    if (joints) {
        for (size_t j = 0; j < n; j++) word((uint32_t)f[j]);
    } else if (times) {
        for (size_t j = 0; j < n; j++) {
            uint64_t ns = (uint64_t)(f[j]*1e9);
            emit(&ns,8);
        }
    } else {
        if (a->normalized) {
            REQUIRE(a->component_type == cgltf_component_type_r_8u ||
                    a->component_type == cgltf_component_type_r_16u);
            const uint8_t *base = cgltf_buffer_view_data(a->buffer_view) + a->offset;
            int width = cgltf_component_size(a->component_type);
            for (size_t j = 0; j < n; ++j) {
                uint16_t c = 0;
                memcpy(&c,base + j/4*a->stride + j%4*width,width);
                float want = c / (width == 1 ? 255.f : 65535.f);
                REQUIRE(!memcmp(&want,f+j,4));
            }
        }
        emit(f,4*n);
    }
}
#define REF(p,table) word((p) ? (uint32_t)((p)-d->table) : UINT32_MAX)
static void fields(const Scene *s) {
    cgltf_data *d = s->doc;
    used = 0;
    size_t start = accessors;
    REF(d->scene,scenes);
    word(d->scenes_count);
    for (size_t i=0; i<d->scenes_count; i++) {
        const cgltf_scene *r = d->scenes+i;
        word(r->nodes_count);
        for (size_t k=0; k<r->nodes_count; k++) REF(r->nodes[k],nodes);
    }
    word(d->nodes_count);
    for (size_t i=0; i<d->nodes_count; i++) {
        const cgltf_node *node = d->nodes+i;
        name(node->name);
        REF(node->parent,nodes); REF(node->mesh,meshes); REF(node->skin,skins);
        if (node->has_matrix) {
            const float *m = node->matrix;
            const float trs[] = {m[12],m[13],m[14],0,0,0,1,m[0],m[5],m[10]};
            for (int k=0; k<12; k++) REQUIRE(k%5 == 0 ? m[k] > 0 : m[k] == 0);
            REQUIRE(m[15] == 1);
            emit(trs,sizeof trs);
        } else {
            emit(node->translation,12); emit(node->rotation,16); emit(node->scale,12);
        }
    }
    word(d->meshes_count);
    for (size_t i=0; i<d->meshes_count; i++) {
        const cgltf_mesh *m = d->meshes+i;
        name(m->name); word(m->weights_count); emit(m->weights,4*m->weights_count);
        word(m->primitives_count);
        for (size_t j=0; j<m->primitives_count; j++) {
            const cgltf_primitive *p = m->primitives+j;
            REQUIRE(p->type == cgltf_primitive_type_triangles && !p->material);
            word(p->attributes[0].data->count);
            static const cgltf_attribute_type kinds[] = {
                cgltf_attribute_type_position,cgltf_attribute_type_normal,
                cgltf_attribute_type_tangent,cgltf_attribute_type_texcoord,
                cgltf_attribute_type_joints,cgltf_attribute_type_weights
            };
            REQUIRE(p->attributes_count == 6);
            for (int k=0; k<6; k++) {
                const cgltf_accessor *a = cgltf_find_accessor(p,kinds[k],0);
                REQUIRE(a);
                array(s,a,kinds[k]==cgltf_attribute_type_joints,0);
            }
            array(s,p->indices,0,0);
            REQUIRE(p->targets_count==1 && p->targets[0].attributes_count==1 &&
                    p->targets[0].attributes[0].type==cgltf_attribute_type_position);
            array(s,p->targets[0].attributes[0].data,0,0);
        }
    }
    word(d->skins_count);
    for (size_t i=0; i<d->skins_count; i++) {
        const cgltf_skin *skin = d->skins+i;
        name(skin->name); word(skin->joints_count);
        for (size_t j=0; j<skin->joints_count; j++) REF(skin->joints[j],nodes);
        array(s,skin->inverse_bind_matrices,0,0);
    }
    word(d->animations_count);
    for (size_t i=0; i<d->animations_count; i++) {
        const cgltf_animation *a = d->animations+i;
        name(a->name); word(a->channels_count);
        for (size_t j=0; j<a->channels_count; j++) {
            const cgltf_animation_channel *c = a->channels+j;
            REF(c->target_node,nodes);
            word(c->target_path); word(c->sampler->interpolation);
            array(s,c->sampler->input,0,1);
            array(s,c->sampler->output,0,0);
        }
    }
    REQUIRE(!d->images_count && !d->materials_count && accessors-start == d->accessors_count);
}

static uint64_t now(void) {
    struct timespec t;
    REQUIRE(!clock_gettime(CLOCK_MONOTONIC,&t));
    return t.tv_sec*UINT64_C(1000000000) + t.tv_nsec;
}
static void toggle(char **fifo, const char *command) {
    if (!fifo || access(fifo[0],F_OK) || access(fifo[1],F_OK)) return;
    char ack[5];
    FILE *f = fopen(fifo[0],"w");
    REQUIRE(f && fputs(command,f)>=0 && !fclose(f));
    f = fopen(fifo[1],"r");
    REQUIRE(f && fread(ack,1,5,f)==5 && !memcmp(ack,"ack\n",5) && !fclose(f));
}

static void edge_cases(void) {
    Input strict[2];
    load("strict.bin",strict,2);
    for (int i=0; i<2; ++i) {
        cgltf_data *d = parse(strict[i]);
        REQUIRE(d);
        cgltf_free(d);
        free(strict[i].data);
    }
    static const char json[] = "{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"translation\":["
        "1.00000005960464477539062500001,1.00000017881393432617187499999,0.1]}]}";
    cgltf_options opt = {0};
    cgltf_data *d = NULL;
    REQUIRE(cgltf_parse(&opt,json,sizeof json-1,&d)==cgltf_result_success);
    REQUIRE(cgltf_validate(d)==cgltf_result_success);
    const uint32_t rounded[] = {0x3f800000,0x3f800002,0x3dcccccd};
    REQUIRE(!memcmp(d->nodes[0].translation,rounded,12));
    cgltf_free(d);
}

static void drop(Scene *s) {
    for (int k=0; k<slots; ++k) free(s->values[k]);
    cgltf_free(s->doc);
}

/* MODE DIR [--perf-fifo CTL ACK | profile] */
int main(int argc, char **argv) {
    REQUIRE(argc >= 2);
    int check = !strcmp(argv[1],"check"), first = !strcmp(argv[1],"first");
    int reject = !strcmp(argv[1],"reject");
    REQUIRE(check || first || reject || !strcmp(argv[1],"decode"));
    int passes = check || first ? 0 : reject ? 64 : 8;
    char **fifo = NULL;
    if (argc == 4 && !strcmp(argv[3],"profile")) passes *= 8;
    else if (argc == 6 && !strcmp(argv[3],"--perf-fifo")) fifo = argv+4;
    else REQUIRE(argc <= 3);
    if (argc > 2) REQUIRE(!chdir(argv[2]));
    Input inputs[count];
    Scene scenes[count];
    unsigned char verdicts[count], digest[32];
    load(reject ? "reject.bin" : "scenes.bin",inputs,count);
    EVP_MD_CTX *ctx = EVP_MD_CTX_new();
    REQUIRE(ctx && EVP_DigestInit_ex(ctx,EVP_sha256(),NULL));
    if (check) edge_cases();
    /* The first pass is not timed. It leaves the documents that the next one replaces. */
    uint64_t start = 0;
    for (int pass=0; pass<=passes; pass++) {
        if (pass == 1) {
            toggle(fifo,"enable\n");
            start = now();
        }
        for (int i=0; i<count; i++) {
            if (reject) {
                cgltf_data *d = parse(inputs[i]);
                verdicts[i] = d == NULL;
                cgltf_free(d);
            } else {
                Scene fresh;
                unpack(inputs[i],&fresh);
                if (pass) drop(scenes+i);
                scenes[i] = fresh;
            }
        }
    }
    uint64_t ns = passes ? now()-start : 0;
    if (passes) toggle(fifo,"disable\n");
    FILE *f = check ? fopen("peer.bin","wb") : NULL;
    for (int i=0; i<count; i++) {
        if (reject) {
            REQUIRE(verdicts[i]==1 && EVP_DigestUpdate(ctx,verdicts+i,1));
        } else {
            fields(scenes+i);
            REQUIRE(EVP_DigestUpdate(ctx,bytes,used));
            if (check) REQUIRE(f && fwrite(bytes,1,used,f)==used);
            drop(scenes+i);
        }
        free(inputs[i].data);
    }
    if (check) REQUIRE(!fclose(f));
    REQUIRE(EVP_DigestFinal_ex(ctx,digest,NULL));
    EVP_MD_CTX_free(ctx);
    printf("{\"op\":\"%s\",\"units\":%d,\"accessors\":%zu,\"values\":%zu,\"digest\":\"",
           argv[1],count*passes,accessors,values);
    for (int i=0; i<32; ++i) printf("%02x",digest[i]);
    printf("\",\"kernel_ns\":%llu}\n",(unsigned long long)ns);
    return 0;
}
