#include <sys/stat.h>

typedef struct { View parameter; int32_t fd; uint32_t access; } InputDir;
typedef struct {
    uint32_t size, abi;
    View *argv;
    word argc;
    View (*env)[2];
    word envc;
    View (*secrets)[3];
    word secretc;
    InputDir *dirs;
    word dirc;
} EmbedInputs;
_Static_assert(sizeof(EmbedInputs) == 72 && sizeof(InputDir) == 24, "v4 input ABI");

#define SPAN(s) (View){(byte *)(s),sizeof(s)-1}
#define TEXT(s) (Buffer){(byte *)(s),sizeof(s)-1,0}
#define BASE_GRANTS "Clock\nRandom\nTelemetry\nTasks\nStderr\nNet=Connect 127.0.0.1/32 1-1"

// One nested path through every path operation. want is the error of a read, and change that
// of a change. rename_dir takes no symlink whatever the grant.
static void linked_name(HirselCoreContext *ctx, word dir, const char *link, word want, word change) {
    char path[5][64];
    Buffer name[5];
    static const char *leaf[] = {"inner","nest","made","file","moved"};
    for (int i = 0; i < 5; ++i) {
        int n = snprintf(path[i],sizeof path[i],"%s/%s",link,leaf[i]);
        name[i] = (Buffer){(byte *)path[i],(word)n,0};
    }
    enum { INNER, NEST, MADE, FILE_, MOVED };
    assert(hirsel_core_host_stat(ctx,46,dir,&name[INNER],0,0).outcome.error.tag == want);
    Outcome r = hirsel_core_host_op(ctx,0,dir,&name[INNER],0,0);
    assert(r.error.tag == want && (want || !hirsel_core_host_op(ctx,3,r.value,NULL,0,0).error.tag));
    assert(hirsel_core_host_op(ctx,43,dir,&name[NEST],0,0).error.tag == want);
    assert(hirsel_core_host_op(ctx,44,dir,&name[NEST],0,0).error.tag == want);
    assert(hirsel_core_host_op(ctx,6,dir,&name[MADE],0,0).error.tag == change);
    r = hirsel_core_host_op(ctx,0,dir,&name[FILE_],3,0);
    assert(r.error.tag == change && (change || !hirsel_core_host_op(ctx,3,r.value,NULL,0,0).error.tag));
    assert(hirsel_core_host_dir_entry(ctx,14,dir,&name[FILE_],&name[MOVED],0).error.tag == change);
    assert(hirsel_core_host_dir_entry(ctx,95,dir,&name[MOVED],&name[INNER],0).error.tag == (change ? change : 3));
    assert(hirsel_core_host_dir_entry(ctx,95,dir,&name[MOVED],&name[FILE_],0).error.tag == change);
    assert(hirsel_core_host_dir_entry(ctx,95,dir,&name[FILE_],&name[MOVED],0).error.tag == change);
    assert(hirsel_core_host_dir_entry(ctx,214,dir,&name[NEST],&name[FILE_],0).error.tag == 2);
    assert(hirsel_core_host_op(ctx,8,dir,&name[MOVED],0,0).error.tag == change);
    assert(hirsel_core_host_op(ctx,94,dir,&name[INNER],0,0).error.tag == 2);
    assert(hirsel_core_host_op(ctx,94,dir,&name[MADE],0,0).error.tag == change);
    assert(hirsel_core_host_op(ctx,6,dir,&name[MADE],0,0).error.tag == change);
    assert(hirsel_core_host_op(ctx,9,dir,&name[MADE],0,0).error.tag == change);
}

static void linked_names(HirselCoreContext *ctx, word dir, bool writable) {
    static const char *in[] = {"in","chain","sub/self"}, *out[] = {"up","back","dip","loop"};
    for (int i = 0; i < 3; ++i) linked_name(ctx,dir,in[i],0,writable ? 0 : 2);
    for (int i = 0; i < 4; ++i) linked_name(ctx,dir,out[i],2,2);
    Buffer final = TEXT("in");
    assert(hirsel_core_host_op(ctx,43,dir,&final,0,0).error.tag == 2);
    assert(hirsel_core_host_op(ctx,44,dir,&final,0,0).error.tag == 2);
}

// Links that stay inside root, then ones that leave it.
static void link_tree(const char *root, bool make) {
    static const char *links[][2] = {{"in","sub"},{"chain","in"},{"sub/self","../sub"},{"up","../away"},
                                     {"loop","loop"},{"dip",NULL},{"back",NULL}};
    char *full = realpath(root,NULL), text[4096];
    int home = open(".",O_RDONLY|O_DIRECTORY);
    assert(full && home >= 0 && !chdir(root));
    if (make) {
        assert(!mkdir("sub",0700) && !mkdir("sub/nest",0700) && !mkdir("../away",0700) && !mkdir("../away/nest",0700));
        int a = open("sub/inner",O_CREAT|O_EXCL|O_WRONLY,0600), b = open("../away/inner",O_CREAT|O_EXCL|O_WRONLY,0600);
        assert(a >= 0 && b >= 0 && !close(a) && !close(b));
        for (int i = 0; i < 5; ++i) assert(!symlink(links[i][1],links[i][0]));
        snprintf(text,sizeof text,"../%s/sub",root);
        assert(!symlink(text,"dip"));
        snprintf(text,sizeof text,"%s/sub",full);
        assert(!symlink(text,"back"));
    } else {
        for (int i = 0; i < 7; ++i) assert(!unlink(links[i][0]));
        // Each removal also shows that nothing else was left or taken.
        assert(!unlink("sub/inner") && !rmdir("sub/nest") && !rmdir("sub"));
        assert(!unlink("../away/inner") && !rmdir("../away/nest") && !rmdir("../away"));
    }
    assert(!fchdir(home) && !close(home));
    free(full);
}

static unsigned entered;
static byte grant_entry(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    ++entered;
    const word *g = cfg->grants;
    assert(cfg->grants_len == 9 || cfg->grants_len == 13);
    for (word i = 0; i < cfg->grants_len; ++i) assert(g[i]);
    int typed = cfg->grants_len == 13;
    word clock = g[typed ? 6 : 4], random = g[typed ? 7 : 5], net = g[typed ? 5 : 7];
    assert(hirsel_core_host_clock(ctx,11,clock,NULL,0,0).value);
    byte bytes[32];
    Buffer draw = {bytes,0,sizeof bytes};
    assert(hirsel_core_host_io(ctx,18,clock,&draw,0,0).error.tag == 2 && !draw.len);
    assert(!hirsel_core_host_io(ctx,18,random,&draw,0,0).error.tag && draw.len == sizeof bytes);
    assert(hirsel_core_net_permits_connect(ctx,net,0,0,0x7f000001,1,0).value == 1);
    assert(!hirsel_core_net_permits_connect(ctx,net,0,0,0x7f000002,1,0).value);
    assert(!hirsel_core_net_permits_connect(ctx,net,0,0,0x7f000001,2,0).value);
    assert(hirsel_core_net_permits_connect(ctx,clock,0,0,0x7f000001,1,0).error.tag == 2);
    Buffer target;
    hirsel_core_launch_target(ctx,&target);
    assert(target.len == strlen("aarch64-apple-ios") && !memcmp(target.data,"aarch64-apple-ios",target.len));
    Buffer marker = TEXT("created");
    if (typed) {
        assert(hirsel_core_host_op(ctx,6,g[1],&marker,0,0).error.tag == 2);
        assert(!hirsel_core_host_op(ctx,6,g[2],&marker,0,0).error.tag);
        if (entered == 2) linked_names(ctx,g[1],false);
        else linked_names(ctx,g[0],true);
        int restart = entered == 3;
        assert(hirsel_core_args_len(ctx,g[9]) == (restart ? 1u : 2u));
        const Buffer *arg = hirsel_core_args_get(ctx,g[9],0);
        if (restart) {
            assert(arg && arg->len == 7 && !memcmp(arg->data,"restart",7));
        } else {
            assert(arg && !arg->len);
            arg = hirsel_core_args_get(ctx,g[9],1);
            assert(arg && arg->len == 8 && !memcmp(arg->data,"snapshot",8));
        }
        Buffer key = TEXT("AMBIENT");
        assert(hirsel_core_env_get(ctx,g[4],&key,0).error.tag == 1);
        assert(hirsel_core_env_get_bytes(ctx,g[4],&key,0).error.tag == 1);
        key = TEXT("SELECTED");
        Outcome get = hirsel_core_env_get(ctx,g[4],&key,0);
        if (restart) {
            assert(get.error.tag == 1 && !hirsel_core_env_len(ctx,g[4],0).value);
        } else {
            const Buffer *value = (const Buffer *)get.value;
            assert(!get.error.tag && value && value->len == 8 && !memcmp(value->data,"original",8));
            key = TEXT("BINARY");
            assert(hirsel_core_env_get(ctx,g[4],&key,0).error.tag == 2);
            get = hirsel_core_env_get_bytes(ctx,g[4],&key,0);
            const Buffer *raw = (const Buffer *)get.value;
            assert(!get.error.tag && raw && raw->len == 1 && raw->data[0] == 0xff && !raw->capacity);
        }
        byte mac[][32] = {
            {0x86,0x28,0x7a,0x11,0x73,0x45,0x6b,0xd7,0x3d,0xd5,0xc1,0x6b,0x3b,0x65,0xbd,0x67,
             0xf7,0xd0,0x43,0xbc,0xec,0xac,0x28,0xe9,0x40,0xf3,0x0b,0x62,0x30,0x2a,0x76,0xd7},
            {0x3b,0xe5,0xd8,0xdd,0xe3,0xce,0xd1,0x86,0x28,0xe6,0xaf,0x17,0x0a,0xc9,0x98,0xc4,
             0x0e,0x1c,0x68,0x4a,0xb4,0x4c,0xdb,0x4d,0xd4,0x5f,0x22,0xbe,0xa6,0xfc,0x53,0xac}
        };
        Buffer message = TEXT("message"), tag = {mac[restart],32,0};
        assert(hirsel_core_secret_verify_hmac_sha256(ctx,g[3],&message,&tag,0).value == 1);
        assert(hirsel_core_secret_hmac_sha256(ctx,g[3],&message,bytes,0).error.tag == 2);
    } else {
        assert(!hirsel_core_host_op(ctx,6,g[0],&marker,0,0).error.tag);
    }
    return launch(ctx,cfg,out);
}

static void embed_grants(void) {
    byte json[] = "{\"entries\":[],\"tables\":[],\"version\":2}", fp[32], detail[128];
    assert(!hirsel_embed_harness_manifest_fp(json,sizeof json-1,fp));
    assert(!mkdir("store",0700) && !mkdir("data",0700) && !mkdir("cache",0700));
    char *store = realpath("store",NULL), *cache = realpath("cache",NULL);
    assert(store && cache);
    View target = SPAN("aarch64-apple-ios");
    HirselCoreEntryRequirement base[] = {{0,0},{10,0},{8,0},{5,0},{2,0},{3,0},{9,0},{1,0},{19,0}};
    EmbedInputs inputs = {.size=sizeof inputs,.abi=4};
    Config cfg = {.size=sizeof cfg,.abi=4,.fp={fp,32},.digest={fp,32},.limit=65536,.credit=128,
                  .timeout=1000,.grants=SPAN(BASE_GRANTS),.bases=SPAN("config=/tmp\ncache=/tmp\ndata=/tmp\nstate=/tmp\n"),
                  .store={(byte *)store,strlen(store)},.inputs=&inputs};
    Output report = {detail,sizeof detail,0};
    word gen = 42;
#define START() hirsel_embed_archive_start((word)&cfg,(word)&gen,(word)&report,(word)json,sizeof json-1, \
        (word)target.data,target.len,65536,(word)base,9,0,0,1,0,0,0,0,grant_entry,0)
    cfg.limit = 1;
    assert(START() == 2 && !gen && report.len >= 32 && !memcmp(detail,"PlaceCapacity(Room { requested: ",32));
    cfg.limit = 65536;
    cfg.credit = 1;
    assert(START() == 2 && report.len == 19 && !memcmp(detail,"ClientBytesTooSmall",19));
    cfg.credit = 128;
    cfg.grants = SPAN("Clock\nRandom\nTasks\nStderr\nNet=Connect 127.0.0.1/32 1-1");
    assert(START() == 2 && !gen);
    cfg.grants = SPAN(BASE_GRANTS ";Connect 127.0.0.1/32 65536-65536");
    assert(START() == 2 && !gen);
    cfg.grants = SPAN(BASE_GRANTS);
    inputs.argc = 1;
    assert(START() == 1 && !gen && !entered);
    inputs.argc = UINT64_MAX;
    assert(START() == 7 && !gen && !entered);
    inputs.argc = 0;
    assert(START() == 0 && gen && entered == 1);
    word active = gen;
    assert(START() == 4 && !gen && entered == 1);
    assert(!hirsel_embed_v4_stop(active,&report) && !rmdir("store/created"));
#undef START

    HirselCoreEntryRequirement typed[] = {{0,0},{0,1},{0,2},{11,0},{7,0},{1,0},{2,0},{3,0},{9,0},{10,0},{8,0},{5,0},{19,0}};
    View names[13] = {SPAN("store_dir"),SPAN("data_dir"),SPAN("cache_dir"),SPAN("api_key")};
    HirselCoreOsConfig os = {.root_limit=65536,.parameters=typed,.parameters_len=13,.target=target};
    assert(!__hirsel_default_embed(NULL,&os,names,NULL,grant_entry,json,sizeof json-1,0));
    memset(typed,0,sizeof typed);
    memset(names,0,sizeof names);
    char *grants = NULL;
    int length = asprintf(&grants,"Dir=%s\n" BASE_GRANTS,cache);
    assert(length > 0);
    cfg.grants = (View){(byte *)grants,(word)length};
    View args[] = {SPAN(""),SPAN("snapshot")};
    View env[][2] = {{SPAN("SELECTED"),SPAN("original")},{SPAN("BINARY"),SPAN("\xff")}};
    View secrets[][3] = {{SPAN("api_key"),SPAN("input-test-sentinel"),SPAN("verify")}};
    int data = open("data",O_RDONLY|O_DIRECTORY), root = open("store",O_RDONLY|O_DIRECTORY);
    assert(data >= 0 && root >= 0);
    InputDir dirs[] = {{SPAN("data_dir"),data,1},{SPAN("store_dir"),root,2}};
    inputs = (EmbedInputs){sizeof inputs,4,args,2,env,2,secrets,1,dirs,2};
    assert(hirsel_embed_v4_start(&cfg,&gen,&report) == 2 && !gen);
    cfg.store = (View){0};
    dirs[0].fd = root;
    assert(hirsel_embed_v4_start(&cfg,&gen,&report) == 2 && !gen);
    dirs[0].fd = data;
    secrets[0][0] = SPAN("data_dir");
    assert(hirsel_embed_v4_start(&cfg,&gen,&report) == 2 && !gen);
    secrets[0][0] = SPAN("api_key");
    env[1][0] = SPAN("SELECTED");
    assert(hirsel_embed_v4_start(&cfg,&gen,&report) == 2 && !gen && entered == 1);
    env[1][0] = SPAN("BINARY");
    link_tree("data",true);
    assert(!hirsel_embed_v4_start(&cfg,&gen,&report) && gen && entered == 2);
    assert(!hirsel_embed_v4_stop(gen,&report) && !rmdir("cache/created"));
    link_tree("data",false);
    link_tree("store",true);
    inputs.argc = 1;
    args[0] = SPAN("restart");
    inputs.envc = 0;
    secrets[0][1] = SPAN("replacement");
    assert(!hirsel_embed_v4_start(&cfg,&gen,&report) && gen && entered == 3);
    assert(!hirsel_embed_v4_stop(gen,&report) && !rmdir("cache/created"));
    link_tree("store",false);
    assert(!close(data) && !close(root));
    assert(!rmdir("store") && !rmdir("data") && !rmdir("cache"));
    free(grants);
    free(store);
    free(cache);
}
#undef BASE_GRANTS
#undef SPAN
#undef TEXT
