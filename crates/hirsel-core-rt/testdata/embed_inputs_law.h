/* Included by the Linux real-Place C host. */
#define BYTES(s) (hirsel_bytes){(const uint8_t *)(s), sizeof(s)-1}

static unsigned descriptor_count(void) {
    DIR *dir = opendir("/proc/self/fd");
    assert(dir);
    unsigned count = 0;
    while (readdir(dir)) ++count;
    assert(closedir(dir) == 0);
    return count;
}

static void denied(hirsel_embed_config *cfg, const char *why) {
    unsigned before = descriptor_count();
    hirsel_runtime runtime = {99};
    memset(reason, 0, sizeof reason);
    assert(hirsel_embed_v4_start(cfg, &runtime, &report) == HIRSEL_REFUSED);
    assert(runtime.generation == 0 && descriptor_count() == before);
    assert(strstr(reason, why) && !strstr(reason, "input-test-sentinel"));
}

static void input_law(hirsel_embed_config cfg, const char *store) {
    char arg[] = "snapshot", value[] = "original", material[] = "input-test-sentinel";
    hirsel_bytes args[] = {{NULL, 0}, BYTES(arg)};
    hirsel_env_value vars[] = {{BYTES("SELECTED"), BYTES(value)}, {BYTES("BINARY"), BYTES("\xff")}};
    hirsel_secret_value secret = {BYTES("api_key"), BYTES(material), BYTES("verify")};
    int data = open(getenv("EMBED_DATA"), O_DIRECTORY|O_RDONLY);
    int root = open(store, O_DIRECTORY|O_RDONLY);
    assert(root >= 0 && data >= 0);
    hirsel_dir_handle pins[] = {{BYTES("data_dir"), data, 1}, {BYTES("store_dir"), root, 2}};
    hirsel_embed_inputs in = {.size=sizeof in, .abi=4, .argv=args, .argc=2,
        .env=vars, .envc=2, .secrets=&secret, .secretc=1, .dirs=pins, .dirc=2};
    cfg.inputs = &in;
    const hirsel_bytes binary = vars[1].name;
    vars[1].name = vars[0].name;
    denied(&cfg, "Duplicate Env");
    const char *reserved[] = {"HIRSEL_TEST_SIM_SEED","HIRSEL_TEST_PROPERTY_CORPUS","LD_PRELOAD","DYLD_INSERT_LIBRARIES","LISTEN_PID","X*"};
    for (size_t i=0; i<sizeof reserved/sizeof *reserved; ++i) {
        vars[1].name = (hirsel_bytes){(const uint8_t *)reserved[i], strlen(reserved[i])};
        denied(&cfg, "Env");
    }
    vars[1].name = binary;
    pins[1].access = 1;
    denied(&cfg, "store_dir");
    pins[1].access = 2;
    pins[0].fd = root;
    denied(&cfg, "StoreOverlapsDir");
    int file = openat(data, "state.bin", O_RDONLY);
    assert(file >= 0);
    pins[0].fd = file;
    denied(&cfg, "DirUnavailable");
    assert(close(file) == 0);
    pins[0].fd = data;
    pins[0].parameter = pins[1].parameter;
    denied(&cfg, "Duplicate Dir");
    pins[0].parameter = BYTES("data_dir");
    secret.parameter = BYTES("absent");
    denied(&cfg, "Undeclared input");
    secret.parameter = BYTES("api_key");
    secret.uses = BYTES("invalid");
    denied(&cfg, "SecretSource");
    secret.uses = BYTES("verify");

    const hirsel_bytes path_grants = cfg.grants;
    char mixed[4096];
    int written = snprintf(mixed, sizeof mixed, "%.*sSecret:api_key=file:%s/state.bin verify\n",
                           (int)path_grants.len, (const char *)path_grants.ptr, getenv("EMBED_DATA"));
    assert(written > 0 && (size_t)written < sizeof mixed);
    cfg.grants = (hirsel_bytes){(const uint8_t *)mixed, (size_t)written};
    denied(&cfg, "Conflicting Secret");
    in.secretc = 0;
    denied(&cfg, "DirSecretOverlap");
    cfg.grants = path_grants;
    denied(&cfg, "GrantMissing(Secret");
    in.secretc = 1;
    in.env = NULL;
    in.envc = 0;
    denied(&cfg, "GrantMissing(Env");
    in.env = vars;
    in.envc = 2;
    assert(mkdirat(root, "first", 0700) == 0);
    int child = openat(root, "first", O_DIRECTORY|O_RDONLY);
    assert(child >= 0 && renameat(root,"first",root,"renamed") == 0);
    pins[0].fd = child;
    denied(&cfg, "StoreOverlapsDir");
    pins[0].fd = root;
    pins[1].fd = child;
    denied(&cfg, "StoreOverlapsDir");
    assert(close(child) == 0 && unlinkat(root,"renamed",AT_REMOVEDIR) == 0);
    pins[0].fd = data;
    pins[1].fd = root;

    hirsel_runtime runtime = {0};
    assert(hirsel_embed_v4_start(&cfg, &runtime, &report) == HIRSEL_OK);
    memset(&in, 0, sizeof in); memset(args, 0, sizeof args); memset(vars, 0, sizeof vars);
    memset(&secret, 0, sizeof secret); memset(pins, 0, sizeof pins);
    memset(arg, 0, sizeof arg); memset(value, 0, sizeof value); memset(material, 0, sizeof material);
    int unrelated = open(getenv("EMBED_CACHE"), O_DIRECTORY|O_RDONLY);
    assert(unrelated >= 0 && dup2(unrelated, data) == data && dup2(unrelated, root) == root);
    pipe_peer peer = open_peer(runtime);
    peer_call(&peer, ENTRY_READ_DATA, 1, (hirsel_bytes){0}, 5000);
    print_hex("snapshot", peer_outcome(&peer));
    uint8_t request[16];
    size_t n = enc_bytes(request, (const uint8_t *)"write", 5);
    peer_call(&peer, ENTRY_WRITE_DIRS, 1, (hirsel_bytes){request,n}, 5000);
    (void)peer_outcome(&peer);
    assert(hirsel_embed_v4_hangup(peer.session) == HIRSEL_OK);
    assert(hirsel_embed_v4_stop(runtime, &report) == HIRSEL_OK);
    assert(close(root)==0 && close(data)==0 && close(unrelated)==0);
    data = open(getenv("EMBED_DATA"), O_DIRECTORY|O_RDONLY);
    assert(data >= 0);
    args[0] = BYTES("restart");
    secret = (hirsel_secret_value){BYTES("api_key"), BYTES("replacement"), BYTES("verify")};
    pins[0] = (hirsel_dir_handle){BYTES("data_dir"), data, 1};
    in = (hirsel_embed_inputs){.size=sizeof in, .abi=HIRSEL_EMBED_ABI,
        .argv=args, .argc=1, .env=vars, .secrets=&secret, .secretc=1, .dirs=pins, .dirc=1};
    cfg.store_dir = (hirsel_bytes){(const uint8_t *)store,strlen(store)};
    hirsel_runtime next = {0};
    assert(hirsel_embed_v4_start(&cfg, &next, &report) == HIRSEL_OK);
    assert(close(data) == 0 && next.generation != runtime.generation);
    peer = open_peer(next);
    peer_call(&peer, ENTRY_READ_DATA, 1, (hirsel_bytes){0}, 5000);
    print_hex("restart", peer_outcome(&peer));
    assert(hirsel_embed_v4_hangup(peer.session) == HIRSEL_OK);
    assert(hirsel_embed_v4_stop(next, &report) == HIRSEL_OK);
    cfg.inputs = NULL;
    denied(&cfg, "GrantMissing");
}
