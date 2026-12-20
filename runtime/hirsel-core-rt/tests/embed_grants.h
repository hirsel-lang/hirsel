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

static unsigned entered;
static byte grant_entry(void *ctx, word *cfg, byte *out) {
    ++entered;
    word *g = (word *)cfg[3];
    assert(cfg[4] == 9 || cfg[4] == 13);
    for (word i = 0; i < cfg[4]; ++i) assert(g[i]);
    int typed = cfg[4] == 13;
    word clock = g[typed ? 6 : 4], random = g[typed ? 7 : 5], net = g[typed ? 5 : 7];
    assert(hirsel_core_host_clock(ctx,11,clock,0,0,0).value);
    byte bytes[32];
    Buffer draw = {bytes,0,sizeof bytes};
    assert(hirsel_core_host_io(ctx,18,clock,&draw,0,0).error == 2 && !draw.len);
    assert(!hirsel_core_host_io(ctx,18,random,&draw,0,0).error && draw.len == sizeof bytes);
    assert(hirsel_core_net_permits_connect(ctx,net,0,0,0x7f000001,1,0).value == 1);
    assert(!hirsel_core_net_permits_connect(ctx,net,0,0,0x7f000002,1,0).value);
    assert(!hirsel_core_net_permits_connect(ctx,net,0,0,0x7f000001,2,0).value);
    assert(hirsel_core_net_permits_connect(ctx,clock,0,0,0x7f000001,1,0).error == 2);
    Buffer target;
    hirsel_core_launch_target(ctx,(word)&target);
    assert(target.len == strlen("aarch64-apple-ios") && !memcmp(target.data,"aarch64-apple-ios",target.len));
    Buffer marker = TEXT("created");
    if (typed) {
        assert(hirsel_core_host_op(ctx,6,g[1],&marker,0,0).error == 2);
        assert(!hirsel_core_host_op(ctx,6,g[2],&marker,0,0).error);
        int restart = entered == 3;
        assert(hirsel_core_args_len(ctx,g[9]) == (restart ? 1u : 2u));
        Buffer *arg = hirsel_core_args_get(ctx,g[9],0);
        if (restart) {
            assert(arg && arg->len == 7 && !memcmp(arg->data,"restart",7));
        } else {
            assert(arg && !arg->len);
            arg = hirsel_core_args_get(ctx,g[9],1);
            assert(arg && arg->len == 8 && !memcmp(arg->data,"snapshot",8));
        }
        Buffer key = TEXT("AMBIENT");
        assert(hirsel_core_env_get(ctx,g[4],&key,0).error == 1);
        key = TEXT("SELECTED");
        Outcome get = hirsel_core_env_get(ctx,g[4],&key,0);
        if (restart) {
            assert(get.error == 1 && !hirsel_core_env_len(ctx,g[4],0).value);
        } else {
            Buffer *value = (Buffer *)get.value;
            assert(!get.error && value && value->len == 8 && !memcmp(value->data,"original",8));
            key = TEXT("BINARY");
            assert(hirsel_core_env_get(ctx,g[4],&key,0).error == 2);
        }
        byte mac[][32] = {
            {0x86,0x28,0x7a,0x11,0x73,0x45,0x6b,0xd7,0x3d,0xd5,0xc1,0x6b,0x3b,0x65,0xbd,0x67,
             0xf7,0xd0,0x43,0xbc,0xec,0xac,0x28,0xe9,0x40,0xf3,0x0b,0x62,0x30,0x2a,0x76,0xd7},
            {0x3b,0xe5,0xd8,0xdd,0xe3,0xce,0xd1,0x86,0x28,0xe6,0xaf,0x17,0x0a,0xc9,0x98,0xc4,
             0x0e,0x1c,0x68,0x4a,0xb4,0x4c,0xdb,0x4d,0xd4,0x5f,0x22,0xbe,0xa6,0xfc,0x53,0xac}
        };
        Buffer message = TEXT("message"), tag = {mac[restart],32,0};
        assert(hirsel_core_secret_verify_hmac_sha256(ctx,g[3],&message,&tag,0).value == 1);
        assert(hirsel_core_secret_hmac_sha256(ctx,g[3],&message,bytes,0).error == 2);
    } else {
        assert(!hirsel_core_host_op(ctx,6,g[0],&marker,0,0).error);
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
    hirsel_requirement base[] = {{0,0},{10,0},{8,0},{5,0},{2,0},{3,0},{9,0},{1,0},{19,0}};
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

    hirsel_requirement typed[] = {{0,0},{0,1},{0,2},{11,0},{7,0},{1,0},{2,0},{3,0},{9,0},{10,0},{8,0},{5,0},{19,0}};
    View names[13] = {SPAN("store_dir"),SPAN("data_dir"),SPAN("cache_dir"),SPAN("api_key")};
    hirsel_os_config os = {.root_limit=65536,.parameters=typed,.parameters_len=13,.target=target};
    assert(!__hirsel_default_embed(NULL,(word *)&os,names,NULL,grant_entry,json,sizeof json-1,0));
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
    assert(!hirsel_embed_v4_start(&cfg,&gen,&report) && gen && entered == 2);
    assert(!hirsel_embed_v4_stop(gen,&report) && !rmdir("cache/created"));
    inputs.argc = 1;
    args[0] = SPAN("restart");
    inputs.envc = 0;
    secrets[0][1] = SPAN("replacement");
    assert(!hirsel_embed_v4_start(&cfg,&gen,&report) && gen && entered == 3);
    assert(!hirsel_embed_v4_stop(gen,&report) && !rmdir("cache/created"));
    assert(!close(data) && !close(root));
    assert(!rmdir("store") && !rmdir("data") && !rmdir("cache"));
    free(grants);
    free(store);
    free(cache);
}
#undef BASE_GRANTS
#undef SPAN
#undef TEXT
