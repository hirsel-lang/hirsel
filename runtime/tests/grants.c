#define _GNU_SOURCE
#include "hirsel_rt.h"
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <signal.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <unistd.h>
#include "openat2.h"

typedef uint64_t word;
typedef uint8_t byte;
#define VIEW(s) {(byte *)(s),sizeof(s)-1}
#define BUFFER(s) (hirsel_buffer){(byte *)(s),sizeof(s)-1,0}
static byte compiler[32]={1}, checker[32]={2}, other[32]={3};
static unsigned runs;
static int no_beneath;
static byte unexpected(void *ctx, const void *request, void *result) {
    (void)ctx; (void)request; (void)result;
    abort();
}
const hirsel_publication_grant __hirsel_publication_grant_v1 = {
    .grant={&hirsel_core_os_compiler_table,
        {0x41,0xcf,0x67,0x94,0xba,0x42,0x00,0xb8,0x39,0xc5,0x35,0x31,0x55,0x5f,0x0f,0x39,0x98,0xdf,0x4c,0xbb,0x01,0xa4,0xd5,0xcb,0x0b,0x94,0xe3,0xca,0x5e,0x23,0x94,0x7d},
        {0x84,0x98,0x3c,0x60,0xf7,0xda,0xad,0xc1,0xcb,0x86,0x98,0x62,0x1f,0x80,0x2c,0x0d,0x9f,0x9a,0x3c,0x3c,0x29,0x5c,0x81,0x07,0x48,0xfb,0x04,0x81,0x15,0xc1,0x86,0xec}},
    .compiler_id={1},.checker_id={2},.verify=unexpected
};
_Static_assert(sizeof(hirsel_publication_request)==112,"publication request ABI");
_Static_assert(sizeof(hirsel_publication_grant)==144,"installed grant ABI");
_Static_assert(sizeof(hirsel_net_rule)==88,"network rule stride");

static int lowest_fd(void) {
    int fd = open("/dev/null",O_RDONLY|O_CLOEXEC);
    assert(fd >= 0 && !close(fd));
    return fd;
}

static void nest(const char *name, unsigned levels) {
    int fd = open("scope",O_RDONLY|O_DIRECTORY);
    assert(fd >= 0);
    for (unsigned i=0;i<levels;i++) {
        const char *step = i ? "d" : name;
        assert(!mkdirat(fd,step,0700));
        int next = openat(fd,step,O_RDONLY|O_DIRECTORY|O_NOFOLLOW);
        assert(next >= 0 && !close(fd));
        fd = next;
    }
    assert(!close(fd));
}

typedef struct { word sender, receiver, available; byte status; } Channel;
typedef struct { byte kind, status; } Transfer;
typedef struct { word first, second; } Pair;
extern Channel hirsel_core_conn_new(void *, word, word, const word *, word, word);
extern Transfer hirsel_core_conn_send(void *, word, word *, word, bool);
extern Pair hirsel_core_conn_receive(void *, word, word *, word, bool);
extern void hirsel_core_client_drop(void *, word);
extern byte hirsel_core_inbox_drop(void *, word);
extern Pair hirsel_core_shared_new(void *, const word *, const word *, word);
extern word hirsel_core_shared_share(word);
extern void hirsel_core_shared_release(void *, word);

// An unread item and the last holder of a Shared give up one hold on what the
// live arm holds: a listener, a Secret or nothing. A received item and the idle
// arms keep theirs.
static void handles_in_transit(void *ctx, word net, word kdf) {
    static const word arms[] = {
        0, 8, 64UL << 32, 96,
        8, 4, 0, 0,
        0, 64 | 32UL << 32, 0, 0,
        16, 5, 0, 0,
    }, node[] = {0, 3, 0, 0};
    word direct[] = {24, (word)arms, 4}, shared[] = {8, (word)node, 1};
    hirsel_buffer salt = BUFFER(""), input = BUFFER("queued"), mac = BUFFER("mac");
    for (word i = 0; i < 15; i++) {
        word tag = i % 3;
        bool sent = i < 12, boxed = !sent || i / 3 % 2, read = i / 6;
        int fd = lowest_fd();
        word socket = hirsel_core_host_listen(ctx,net,0,0,0x7f000001,0,8,0).value;
        word key = hirsel_core_secret_derive_hmac_sha256(ctx,kdf,&salt,&input,&mac,0).value;
        assert(socket && key && lowest_fd() != fd);
        assert(hirsel_core_secret_share(ctx,key) == key);
        word item[3] = {tag, socket, key}, got[3] = {0};
        if (boxed) item[0] = hirsel_core_shared_new(ctx,item,direct,24).first;
        assert(!boxed || item[0]);
        if (sent) {
            word *cross = boxed ? shared : direct;
            Channel c = hirsel_core_conn_new(ctx,1,0,cross,cross[0],0);
            assert(c.sender && c.receiver && !c.status);
            Transfer t = hirsel_core_conn_send(ctx,c.sender,item,0,false);
            assert(!t.kind && !t.status);
            if (read) assert(!hirsel_core_conn_receive(ctx,c.receiver,got,0,false).first && !memcmp(got,item,cross[0]));
            assert(lowest_fd() != fd);
            hirsel_core_client_drop(ctx,c.sender);
            assert(!hirsel_core_inbox_drop(ctx,c.receiver));
        }
        if (read && boxed) {
            assert(hirsel_core_shared_share(item[0]) == item[0]);
            hirsel_core_shared_release(ctx,item[0]);
            assert(lowest_fd() != fd);
            hirsel_core_shared_release(ctx,item[0]);
        }
        bool dropped = boxed || !read;
        assert((lowest_fd() == fd) == (dropped && tag == 0));
        int holds = 0;
        for (; hirsel_core_secret_share(ctx,key); holds++) {
            hirsel_core_secret_drop(ctx,key);
            hirsel_core_secret_drop(ctx,key);
        }
        assert(holds == (dropped && tag == 1 ? 1 : 2));
        hirsel_core_socket_drop(ctx,socket);
        assert(lowest_fd() == fd);
    }
}

static atomic_int swapping;
static void *swap(void *arg) {
    (void)arg;
    while (atomic_load(&swapping)) {
        int rc = renameat2(AT_FDCWD,"scope/race/sub",AT_FDCWD,"scope/lure",RENAME_EXCHANGE);
        assert(!rc || errno == ENOENT);
    }
    return NULL;
}

// A directory of mode 0111 can be searched but not listed.
static void search_only(void *ctx, word rw, word ro) {
    hirsel_buffer shut=BUFFER("shut"), file=BUFFER("file"), below=BUFFER("shut/sub/new"), sub=BUFFER("sub");
    hirsel_buffer moved=BUFFER("shut/sub/moved"), up=BUFFER(".."), door=BUFFER("door"), dot=BUFFER(".");
    word refused = ((word)EACCES << 32) | 2;
    assert(!mkdir("scope/shut",0700) && !mkdir("scope/shut/sub",0700) && !symlink("../../outside","scope/shut/door"));
    int fd = open("scope/shut/file",O_CREAT|O_EXCL|O_WRONLY,0600);
    assert(fd >= 0 && !close(fd));
    assert(!hirsel_core_host_op(ctx,17,hirsel_core_host_op(ctx,43,rw,&shut,0,0).value,NULL,0,0).error);
    assert(!chmod("scope/shut",0111));
    for (int i=0;i<2;i++) {
        word view = i ? ro : rw, child = hirsel_core_host_op(ctx,43,view,&shut,0,0).value;
        assert(child && hirsel_core_host_stat(ctx,46,child,&file,0,0).inode);
        assert(!hirsel_core_host_op(ctx,43,child,&sub,0,0).error);
        assert(hirsel_core_host_op(ctx,43,child,&up,0,0).error && hirsel_core_host_op(ctx,43,child,&door,0,0).error);
        // Root may list any directory.
        if (geteuid()) {
            assert(hirsel_core_host_op(ctx,44,view,&shut,0,0).error == refused);
            assert(hirsel_core_host_op(ctx,44,child,NULL,0,0).error == refused);
            assert(hirsel_core_host_op(ctx,17,child,NULL,0,0).error == refused);
            assert(hirsel_core_host_dir_entry(ctx,86,child,&dot,NULL,0).error == refused);
        }
    }
    assert(!hirsel_core_host_op(ctx,6,rw,&below,0,0).error);
    assert(!hirsel_core_host_rename_dir(ctx,rw,&below,&moved,0).error);
    assert(!hirsel_core_host_op(ctx,9,rw,&moved,0,0).error);
    assert(!chmod("scope/shut",0700) && !hirsel_core_host_op(ctx,9,rw,&shut,0,0).error);
}

static void remove_trees(void *ctx, word dir) {
    int fd = lowest_fd();
    struct stat st;
    hirsel_buffer deep = BUFFER("deep"), race = BUFFER("race");
    nest("deep",600);
    struct rlimit saved, few;
    assert(!getrlimit(RLIMIT_NOFILE,&saved));
    few = saved;
    few.rlim_cur = fd + 300;
    assert(!setrlimit(RLIMIT_NOFILE,&few));
    assert(hirsel_core_host_op(ctx,9,dir,&deep,0,0).error == (((word)EMFILE << 32) | 5));
    assert(lowest_fd() == fd && !setrlimit(RLIMIT_NOFILE,&saved));
    assert(!hirsel_core_host_op(ctx,9,dir,&deep,0,0).error);
    assert(lstat("scope/deep",&st) && errno == ENOENT && lowest_fd() == fd);

    assert(!mkdir("victim",0700) && !mkdir("victim/keep",0700));
    for (unsigned i=0;i<200;i++) {
        assert(!mkdir("scope/race",0700) && !mkdir("scope/race/sub",0700) && !mkdir("scope/race/sub/keep",0700));
        assert(!symlink("../../victim","scope/lure"));
        pthread_t thread;
        atomic_store(&swapping,1);
        assert(!pthread_create(&thread,NULL,swap,NULL));
        hirsel_core_host_op(ctx,9,dir,&race,0,0);
        atomic_store(&swapping,0);
        assert(!pthread_join(thread,NULL));
        assert(!stat("victim/keep",&st) && lowest_fd() == fd);
        hirsel_buffer lure = BUFFER("lure");
        if (!lstat("scope/race",&st)) assert(!hirsel_core_host_op(ctx,9,dir,&race,0,0).error);
        if (!lstat("scope/lure",&st)) assert(!hirsel_core_host_op(ctx,9,dir,&lure,0,0).error);
    }
    assert(!stat("victim/keep",&st));
}

static byte root(void *ctx, word *cfg, byte *out) {
    (void)out;
    runs++;
    word *g = (void *)cfg[3];
    assert(cfg[4] == 12);
    assert(!setenv("DEMO","changed",1));
    hirsel_buffer key = BUFFER("DEMO");
    hirsel_outcome get = hirsel_core_env_get(ctx,g[0],&key,0);
    assert(get.value && !get.error);
    hirsel_buffer *value = (void *)get.value;
    assert(value->len == 7 && !memcmp(value->data,"allowed",7) && !value->cap);
    assert(hirsel_core_env_get(ctx,g[1],&key,0).error);
    key = BUFFER("DEMO_PRIVATE");
    assert(hirsel_core_env_get(ctx,g[0],&key,0).error == 1);
    hirsel_buffer unset[] = {BUFFER("ABSENT"),BUFFER("D"),BUFFER("DEM"),BUFFER("DEMOS"),BUFFER("OMED")};
    for (unsigned i=0;i<sizeof unset/sizeof *unset;i++) {
        get = hirsel_core_env_get(ctx,g[0],&unset[i],0);
        assert(!get.error && !get.value);
    }
    hirsel_buffer uncovered[] = {BUFFER(""),BUFFER("DE"),BUFFER("DEMOSS"),BUFFER("DEMO,D"),BUFFER("DEMO=")};
    for (unsigned i=0;i<sizeof uncovered/sizeof *uncovered;i++)
        assert(hirsel_core_env_get(ctx,g[0],&uncovered[i],0).error == 1);
    assert(hirsel_core_env_len(ctx,g[0],0).value == 1);
    value = (void *)hirsel_core_env_name(ctx,g[0],0,0).value;
    assert(value && value->len == 4 && !memcmp(value->data,"DEMO",4));
    byte bytes[128] = {0};
    hirsel_buffer buffer = {bytes,0,sizeof bytes};
    assert(hirsel_core_secret_wrap(ctx,g[0],g[1],&buffer,0).error && !buffer.len);
    buffer.cap=88;
    assert(hirsel_core_secret_wrap(ctx,g[1],g[1],&buffer,0).error && !buffer.len);
    buffer.cap=128;
    assert(hirsel_core_secret_wrap(ctx,g[1],g[1],&buffer,0).written == 89);
    assert(buffer.len == 89 && !memcmp(bytes,"\3\4\0\0\0wrap",9));
    byte sealed[89];
    memcpy(sealed,bytes,89);
    buffer.len=0;
    assert(hirsel_core_secret_share(ctx,g[1]) == g[1]);
    hirsel_core_secret_drop(ctx,g[1]);
    assert(hirsel_core_secret_wrap(ctx,g[1],g[1],&buffer,0).written == 89);
    assert(memcmp(sealed+9,bytes+9,32) && memcmp(sealed+41,bytes+41,32));
    buffer.len=0;
    hirsel_core_secret_drop(ctx,g[1]);
    assert(!hirsel_core_secret_share(ctx,g[1]));
    assert(hirsel_core_secret_wrap(ctx,g[1],g[1],&buffer,0).error && !buffer.len);
    static const byte expected[32] = {
        0xb0,0x34,0x4c,0x61,0xd8,0xdb,0x38,0x53,0x5c,0xa8,0xaf,0xce,0xaf,0x0b,0xf1,0x2b,
        0x88,0x1d,0xc2,0x00,0xc9,0x83,0x3d,0xa7,0x26,0xe9,0x37,0x6c,0x2e,0x32,0xcf,0xf7
    };
    hirsel_buffer message = BUFFER("Hi There");
    assert(hirsel_core_secret_wrap(ctx,g[9],g[9],&buffer,0).error && !buffer.len);
    assert(!hirsel_core_secret_hmac_sha256(ctx,g[9],&message,bytes,0).error && !memcmp(bytes,expected,32));
    hirsel_buffer tag={bytes,32,0}, mac=BUFFER("mac"), wrap=BUFFER("wrap"), empty=BUFFER("");
    assert(hirsel_core_secret_verify_hmac_sha256(ctx,g[9],&message,&tag,0).value == 1);
    bytes[31] ^= 1;
    assert(!hirsel_core_secret_verify_hmac_sha256(ctx,g[9],&message,&tag,0).value);
    assert(hirsel_core_secret_hmac_sha256(ctx,g[11],&message,bytes,0).error);
    assert(hirsel_core_secret_derive_hmac_sha256(ctx,g[9],&empty,&message,&mac,0).error);
    assert(hirsel_core_secret_derive_hmac_sha256(ctx,g[11],&empty,&message,&wrap,0).error);
    word child=hirsel_core_secret_derive_hmac_sha256(ctx,g[11],&empty,&message,&mac,0).value;
    assert(child && !hirsel_core_secret_hmac_sha256(ctx,child,&message,bytes,0).error);
    hirsel_core_secret_drop(ctx,child);
    assert(!hirsel_core_secret_share(ctx,child));
    child=hirsel_core_secret_derive_digest(ctx,g[11],1,&message,0,&empty,&mac,0).value;
    assert(child && !hirsel_core_secret_hmac_sha256(ctx,child,&message,bytes,0).error);
    hirsel_core_secret_drop(ctx,child);
    assert(hirsel_core_host_clock(ctx,11,g[3],0,0,0).value);
    assert(hirsel_core_host_io(ctx,18,g[3],&buffer,0,0).error && !buffer.len);
    assert(!hirsel_core_host_io(ctx,18,g[4],&buffer,0,0).error && buffer.len == sizeof bytes);
    assert(hirsel_core_host_listen(ctx,g[4],0,0,0x7f000001,0,8,0).error);
    assert(hirsel_core_host_listen(ctx,g[5],0,0,0x7f000002,0,8,0).error);
    assert(hirsel_core_host_listen(ctx,g[5],0,0,0x7f000001,0,8,0).port);
    handles_in_transit(ctx,g[5],g[11]);
    assert(g[6] == 10);
    uint32_t crc = 0;
    assert(!hirsel_core_crc32_work(ctx,&crc,(const byte *)"1234",4,0));
    assert(!hirsel_core_crc32_work(ctx,&crc,(const byte *)"56789",5,0));
    assert(crc == 0xcbf43926);
    uint32_t words[8] = {0}, reference[8] = {0};
    hirsel_core_sha256_blocks(reference,bytes,2);
    assert(!hirsel_core_sha256_blocks_work(ctx,words,bytes,2,0));
    assert(!memcmp(reference,words,sizeof words));
    hirsel_buffer path = BUFFER("data");
    hirsel_outcome opened = hirsel_core_host_op(ctx,0,g[2],&path,1,0);
    if (no_beneath) {
        assert(!opened.value && opened.error == ((38UL << 32) | 5));
        opened = hirsel_core_host_dir_entry(ctx,81,g[2],&path,NULL,0);
        assert(!opened.value && opened.error == ((38UL << 32) | 5));
    } else {
    assert(opened.value && !opened.error);
    word file = opened.value;
    hirsel_buffer write_buf = BUFFER("contents");
    assert(hirsel_core_host_op(ctx,2,file,&write_buf,0,0).written == 8);
    assert(!hirsel_core_host_op(ctx,3,file,NULL,0,0).error);
    assert(hirsel_core_host_op(ctx,2,file,&write_buf,0,0).error);
    hirsel_buffer fresh = BUFFER("fresh");
    struct stat made;
    mode_t mask = umask(0002);
    file = hirsel_core_host_op(ctx,0,g[2],&fresh,4,0).value;
    umask(mask);
    assert(file && !stat("scope/fresh",&made) && !made.st_size && (made.st_mode & 0777) == 0664);
    // The file size limit splits one write into a short count and then EFBIG.
    struct rlimit all, small;
    assert(!getrlimit(RLIMIT_FSIZE,&all) && signal(SIGXFSZ,SIG_IGN) != SIG_ERR);
    small = (struct rlimit){5,all.rlim_max};
    assert(!setrlimit(RLIMIT_FSIZE,&small));
    hirsel_outcome cut = hirsel_core_host_op(ctx,2,file,&write_buf,0,0);
    assert(!setrlimit(RLIMIT_FSIZE,&all));
    assert(cut.error == ((27UL << 32) | 5) && cut.written == 5 && !cut.value && !cut.status);
    assert(!stat("scope/fresh",&made) && made.st_size == 5);
    assert(!hirsel_core_host_op(ctx,3,file,NULL,0,0).error);
    for (byte mode = 5; mode <= 6; mode++) {
        assert(hirsel_core_host_op(ctx,0,g[8],&fresh,mode,0).error);
        file = hirsel_core_host_op(ctx,0,g[2],&fresh,mode,0).value;
        assert(file && !stat("scope/fresh",&made) && !made.st_size);
        assert(hirsel_core_host_op(ctx,2,file,&write_buf,0,0).written == 8);
        assert(!stat("scope/fresh",&made) && made.st_size == 8);
        assert(!hirsel_core_host_op(ctx,3,file,NULL,0,0).error);
    }
    assert(hirsel_core_host_op(ctx,0,g[8],&fresh,7,0).error == ((0x40000001UL << 32) | 5));
    assert(hirsel_core_host_op(ctx,0,g[2],&fresh,8,0).error == 2);
    assert(!unlink("scope/fresh"));
    assert((hirsel_core_host_op(ctx,0,g[8],&fresh,7,0).error & 255) == 1);
    hirsel_stat_outcome stat = hirsel_core_host_stat(ctx,46,g[2],&path,0,0);
    assert(stat.outcome.value == 8 && stat.inode && !stat.outcome.kind);
    assert(hirsel_core_host_op(ctx,0,g[8],&path,1,0).error);
    file = hirsel_core_host_op(ctx,0,g[8],&path,0,0).value;
    assert(file && hirsel_core_host_stat(ctx,47,file,NULL,0,0).inode == stat.inode);
    buffer.len = 0;
    assert(hirsel_core_host_op(ctx,1,file,&buffer,0,0).value == 8);
    assert(buffer.len == 8 && !memcmp(bytes,"contents",8));
    assert(!hirsel_core_host_op(ctx,3,file,NULL,0,0).error);
    hirsel_buffer exe=BUFFER("tool"), link=BUFFER("tool-link"), bad=BUFFER("a/b");
    assert(hirsel_core_host_dir_entry(ctx,84,g[8],&exe,NULL,0).error);
    assert(hirsel_core_host_dir_entry(ctx,84,g[2],&bad,NULL,0).error);
    file = hirsel_core_host_dir_entry(ctx,84,g[2],&exe,NULL,0).value;
    assert(file && hirsel_core_host_dir_entry(ctx,82,file,NULL,NULL,0).value == 1);
    assert(hirsel_core_host_dir_entry(ctx,84,g[2],&exe,NULL,0).error);
    assert(!hirsel_core_host_op(ctx,3,file,NULL,0,0).error);
    file = hirsel_core_host_dir_entry(ctx,81,g[8],&exe,NULL,0).value;
    assert(file && !hirsel_core_host_op(ctx,3,file,NULL,0,0).error);
    assert(!hirsel_core_host_dir_entry(ctx,85,g[2],&link,&exe,0).error);
    buffer.len=1; buffer.cap=4; bytes[1]=7;
    assert(hirsel_core_host_dir_entry(ctx,83,g[8],&link,&buffer,0).error == 6);
    assert(buffer.len == 1 && bytes[1] == 7);
    buffer.cap=sizeof bytes;
    assert(hirsel_core_host_dir_entry(ctx,83,g[8],&link,&buffer,0).value == 4);
    assert(buffer.len == 5 && !memcmp(bytes+1,"tool",4));
    hirsel_buffer sub=BUFFER("sub"), renamed=BUFFER("renamed");
    assert(!hirsel_core_host_op(ctx,6,g[2],&sub,0,0).error);
    assert(hirsel_core_host_rename_dir(ctx,g[2],&sub,&exe,0).error);
    assert(!hirsel_core_host_rename_dir(ctx,g[2],&sub,&renamed,0).error);
    word listing = hirsel_core_host_op(ctx,44,g[8],NULL,0,0).value;
    byte page[4096];
    hirsel_buffer entries={page,0,sizeof page};
    assert(listing && hirsel_core_host_op(ctx,45,listing,&entries,0,0).value == 6);
    assert(!hirsel_core_host_op(ctx,48,listing,NULL,0,0).error);
    assert(hirsel_core_host_op(ctx,45,listing,&entries,0,0).error);
    hirsel_buffer nested=BUFFER("renamed/inner"), escaped=BUFFER("alias/inner");
    assert(hirsel_core_host_op(ctx,6,g[2],&escaped,0,0).error);
    assert(!hirsel_core_host_op(ctx,6,g[2],&nested,0,0).error);
    // A regular open follows no link in its path, even one that stays inside.
    assert(!symlink("renamed/inner","scope/through") && !linkat(AT_FDCWD,"scope/tool",AT_FDCWD,"scope/renamed/inner/tool",0));
    hirsel_buffer plain=BUFFER("renamed/inner/tool"), linked=BUFFER("through/tool"), above=BUFFER("renamed/../tool");
    hirsel_buffer lost=BUFFER("renamed/none/tool"), folder=BUFFER("renamed/inner"), outside=BUFFER("alias/data");
    byte deep[4096];
    for (size_t i=0;i<sizeof deep;i++) deep[i] = i % 2 && i + 1 < sizeof deep ? '/' : 'n';
    hirsel_buffer longest={deep,4095,0}, over={deep,4096,0};
    int lowest = lowest_fd();
    for (int i=0;i<2;i++) {
        word from = g[i ? 8 : 2];
        file = hirsel_core_host_dir_entry(ctx,81,from,&plain,NULL,0).value;
        assert(file && !hirsel_core_host_op(ctx,3,file,NULL,0,0).error);
        file = hirsel_core_host_op(ctx,0,from,&linked,0,0).value;
        assert(file && !hirsel_core_host_op(ctx,3,file,NULL,0,0).error);
        hirsel_buffer *refused[] = {&linked,&outside,&above,&folder,&link};
        for (size_t j=0;j<sizeof refused/sizeof *refused;j++)
            assert((hirsel_core_host_dir_entry(ctx,81,from,refused[j],NULL,0).error & 255) == 2);
        assert((hirsel_core_host_dir_entry(ctx,81,from,&lost,NULL,0).error & 255) == 1);
        assert((hirsel_core_host_dir_entry(ctx,81,from,&longest,NULL,0).error & 255) == 1);
        assert(hirsel_core_host_dir_entry(ctx,81,from,&over,NULL,0).error == ((36UL << 32) | 5));
    }
    assert(lowest_fd() == lowest && !unlink("scope/through") && !unlink("scope/renamed/inner/tool"));
    hirsel_buffer nested_link=BUFFER("renamed/inner/link");
    assert(!hirsel_core_host_rename(ctx,g[2],&link,&nested_link,0).error);
    assert(hirsel_core_host_op(ctx,9,g[8],&renamed,0,0).error);
    assert(!hirsel_core_host_op(ctx,9,g[2],&renamed,0,0).error);
    assert(hirsel_core_host_stat(ctx,46,g[2],&exe,0,0).inode);
    assert(hirsel_core_host_stat(ctx,46,g[2],&renamed,0,0).outcome.error);
    remove_trees(ctx,g[2]);
    search_only(ctx,g[2],g[8]);

    }
    hirsel_buffer denied[] = {BUFFER("../outside"),BUFFER("/outside"),BUFFER("alias"),BUFFER("hard"),BUFFER("data\0suffix")};
    for (size_t i=0;i<sizeof denied/sizeof *denied;i++) {
        assert(hirsel_core_host_op(ctx,0,g[2],&denied[i],1,0).error);
        hirsel_stat_outcome named = hirsel_core_host_stat(ctx,46,g[2],&denied[i],0,0);
        if (i == 2 && !no_beneath) assert(!named.outcome.error && named.outcome.kind == 2 && named.outcome.value == 10);
        else assert(named.outcome.error);
    }
    hirsel_buffer source=BUFFER("source"), guest=BUFFER("guest");
    const hirsel_publication_grant *installed=&__hirsel_publication_grant_v1;
    hirsel_publication_grant copy=*installed;
    byte data[49] = "HIRRECIP\0\021\0\024\0";
    hirsel_buffer recipe = {data,sizeof data,0};
    hirsel_publication_request request = {.kind=3,.recipe_bytes=sizeof data,.digest={
        0x60,0x78,0x8b,0x0c,0xb2,0x4c,0xd3,0x93,0x6c,0x05,0x8f,0x3c,0xfd,0xe3,0xf2,0xc3,0x1a,0x0b,0xce,0xda,0x11,0x39,0x8c,0x7b,0x54,0xef,0xc1,0xfc,0x53,0xe4,0x43,0x5d}};
#define CALL(c,i,p,a,b) (request.compiler=(c),request.input=(i),hirsel_core_publication_receive(ctx,p,a,b,&request,&recipe,0))
    assert(CALL(g[6],g[10],installed,compiler,checker).error);
    assert(CALL(g[7],g[6],installed,compiler,checker).error);
    assert(CALL(g[7],g[10],&copy,compiler,checker).error);
    assert(CALL(g[7],g[10],installed,other,checker).error);
    assert(CALL(g[7],g[10],installed,compiler,other).error);
    data[48] ^= 1;
    assert(CALL(g[7],g[10],installed,compiler,checker).error);
    data[48] ^= 1;
    request.recipe_bytes--;
    assert(CALL(g[7],g[10],installed,compiler,checker).error);
    request.recipe_bytes++;
    assert(CALL(g[7],g[10],installed,compiler,checker).value == 1);
    assert(hirsel_core_compiler_verify_image(ctx,g[7],false,&source).value == 1);
    assert(hirsel_core_compiler_verify_image(ctx,g[7],true,&guest).value == 1);
    assert(hirsel_core_compiler_verify_image(ctx,g[7],false,&guest).error);
    assert(hirsel_core_compiler_verify_image(ctx,g[6],true,&guest).error);
    return 0;
}

static unsigned keyed, skip;
static byte sourced(void *ctx, word *cfg, byte *out) {
    (void)out;
    keyed++;
    word *g = (void *)cfg[3];
    byte tags[2][32];
    hirsel_buffer message = BUFFER("Hi There");
    for (int i=0;i<2;i++) assert(!hirsel_core_secret_hmac_sha256(ctx,g[skip+i],&message,tags[i],0).error);
    assert(!memcmp(tags[0],tags[1],32));
    return 0;
}

static void put(const char *path, const char *text) {
    int fd = open(path,O_CREAT|O_TRUNC|O_WRONLY,0600);
    assert(fd >= 0 && write(fd,text,strlen(text)) == (ssize_t)strlen(text) && !close(fd));
}

// The value.key file holds what each source must give.
static void sources(void) {
    hirsel_requirement grants[] = {{11,0},{11,1},{7,0}};
    hirsel_requirement first[] = {{7,0},{11,0},{11,1}};
    hirsel_view secret[][3] = {{VIEW("plain"),VIEW("file:value.key"),VIEW("mac")},{VIEW("held"),VIEW("env:ROOT"),VIEW("mac")}};
    hirsel_os_config config = {.root_limit=1048576,.grant_mask=0x80,.parameters=grants,.parameters_len=3,
        .secret_grants=secret,.secret_grants_len=2,.env_patterns=VIEW("DEMO,ROO,ROOTS")};
#define RUN() hirsel_core_os_run(&config,NULL,sourced)
    put("value.key"," a='b'#\t");
    assert(!setenv("ROOT"," a='b'#\t",1) && !RUN() && keyed == 1);
    hirsel_view covering[] = {VIEW("ROOT"),VIEW("DEMO,ROOT"),VIEW("ROOT,DEMO"),VIEW("RO*"),VIEW("*")};
    for (unsigned i=0;i<sizeof covering/sizeof *covering;i++) {
        config.env_patterns = covering[i];
        config.parameters = grants;
        assert(RUN() == 103);
        config.parameters = first;
        assert(RUN() == 103);
    }
    config.parameters = grants;
    config.env_patterns = (hirsel_view)VIEW("DEMO");
    assert(!setenv("ROOT","",1) && RUN() == 103 && !unsetenv("ROOT") && RUN() == 103 && keyed == 1);
    secret[1][1] = (hirsel_view)VIEW("dotenv:a#b.env#KEY");
    put("a#b.env","# note\r\nB=1\nKEY=' a='b'#\t'\n");
    assert(RUN() == 103);
    put("a#b.env","# note\r\nB=1\nKEY= a='b'#\t\n");
    assert(!RUN() && keyed == 2);
    assert(!chmod("a#b.env",0644) && RUN() == 103 && !chmod("a#b.env",0600));
    hirsel_view dirs[] = {VIEW("\0ro:.")};
    hirsel_requirement rooted[] = {{0,0},{11,0},{11,1},{7,0}};
    assert(!mkdir("apart",0700));
    config.directories = dirs;
    config.directories_len = 1;
    config.parameters = rooted;
    config.parameters_len = 4;
    secret[0][1] = (hirsel_view)VIEW("env:ROOT");
    assert(!setenv("ROOT"," a='b'#\t",1) && RUN() == 103);
    dirs[0] = (hirsel_view)VIEW("\0ro:apart");
    skip = 1;
    assert(!RUN() && keyed == 3);
    // Both sources are variables, so no source file lies under a refused root.
    hirsel_view dotenv = secret[1][1];
    secret[1][1] = secret[0][1];
    assert(!symlink("/proc","system"));
    hirsel_view shown[] = {VIEW("/"),VIEW("\0ro:/"),VIEW("/proc/.."),VIEW("/proc"),VIEW("\0ro:/proc/self/."),VIEW("\0ro:system/.")};
    for (unsigned i=0;i<sizeof shown/sizeof *shown;i++) {
        dirs[0] = shown[i];
        assert(RUN() == 103);
    }
    dirs[0] = (hirsel_view)VIEW("\0ro:apart");
    assert(!RUN() && keyed == 4 && !unsetenv("ROOT"));
    secret[0][1] = (hirsel_view)VIEW("file:value.key");
    secret[1][1] = dotenv;
    dirs[0] = (hirsel_view)VIEW("\0ro:system/.");
    assert(!RUN() && keyed == 5 && !unlink("system"));
    config.directories_len = 0;
    config.parameters = grants;
    config.parameters_len = 3;
    static const char *const malformed[] = {"env:","env:1A","env:A-B","dotenv:a#","dotenv:#KEY","dotenv:KEY","dotenv:a#1"};
    for (unsigned i=0;i<sizeof malformed/sizeof *malformed;i++) {
        secret[1][1] = (hirsel_view){(byte *)malformed[i],strlen(malformed[i])};
        assert(RUN() == 103);
    }
    assert(!rmdir("apart") && !unlink("a#b.env") && !unlink("value.key"));
}

int main(void) {
    sources();
    no_beneath = missing_openat2();
    hirsel_requirement grants[] = {{7,0},{11,0},{0,0},{2,0},{3,0},{1,0},{9,0},{15,0},{0,1},{11,1},{6,0},{11,2}};
    hirsel_view dirs[] = {VIEW("scope"),VIEW("\0ro:scope")};
    hirsel_view secret[][3] = {{VIEW("kek"),VIEW("file:demo.key"),VIEW("wrap")},{VIEW("auth"),VIEW("file:auth.key"),VIEW("mac")},
        {VIEW("derive"),VIEW("file:auth.key"),VIEW("verify kdf digest")}};
    hirsel_net_rule rule = {.dir=1,.lo=0x7f000001,.bits=32,.last=65535};
    hirsel_os_config config = {.root_limit=1048576,.directories=dirs,.directories_len=2,
        .grant_mask=0x82ce,.parameters=grants,.parameters_len=12,.net_rules=&rule,.net_rules_len=1,
        .secret_grants=secret,.secret_grants_len=3,
        .env_patterns=VIEW("OMED,DEMOS,DEMO,D,DEM,ABSENT"),.compiler_ops=&__hirsel_publication_grant_v1.grant};
    assert(!mkdir("scope",0700) && !symlink("../outside","scope/alias"));
    byte auth[20];
    memset(auth,0x0b,sizeof auth);
    int source = open("auth.key",O_CREAT|O_EXCL|O_WRONLY,0600);
    assert(source >= 0 && write(source,auth,sizeof auth) == sizeof auth && !close(source));
    int fd = open("outside",O_CREAT|O_EXCL|O_WRONLY,0600);
    assert(fd >= 0 && write(fd,"saved",5) == 5 && !close(fd));
    assert(!setenv("DEMO","allowed",1) && !setenv("DEMO_PRIVATE","hidden",1) && !unsetenv("ABSENT"));
#define REFUSED() assert(hirsel_core_os_run(&config,NULL,root) == 103 && !runs)
    REFUSED();
    fd = open("demo.key",O_CREAT|O_EXCL|O_RDWR,0600);
    assert(fd >= 0);
    REFUSED();
    assert(!ftruncate(fd,1048577));
    REFUSED();
    byte sample[32];
    for (unsigned i=0;i<32;i++) sample[i]=1+i;
    assert(!ftruncate(fd,0) && write(fd,sample,32) == 32 && !fchmod(fd,0644));
    REFUSED();
    assert(!fchmod(fd,0600) && !close(fd) && !link("demo.key","scope/hard"));
    grants[1].index = 1;
    REFUSED();
    grants[1].index = 0;
    config.compiler_ops = NULL;
    REFUSED();
    config.compiler_ops = &__hirsel_publication_grant_v1.grant;
    config.env_patterns = (hirsel_view)VIEW("LD_PRELOAD");
    REFUSED();
    config.env_patterns = (hirsel_view)VIEW("OMED,DEMOS,DEMO,D,DEM,ABSENT");
    // Secrets come first in the row order, and the roots that hold them last.
    fd = open("scope/in.key",O_CREAT|O_EXCL|O_WRONLY,0600);
    assert(fd >= 0 && write(fd,sample,32) == 32 && !close(fd) && !symlink("scope","link"));
    hirsel_view saved = secret[2][1];
    secret[2][1] = (hirsel_view)VIEW("file:scope/in.key");
    REFUSED();
    secret[2][1] = (hirsel_view)VIEW("file:link/in.key");
    REFUSED();
    secret[2][1] = saved;
    dirs[1] = (hirsel_view)VIEW("\0ro:.");
    REFUSED();
    dirs[1] = (hirsel_view)VIEW("\0ro:/");
    REFUSED();
    dirs[1] = (hirsel_view)VIEW("\0ro:scope");
    assert(!unlink("scope/in.key") && !unlink("link"));
    hirsel_view names[12] = {[1]=VIEW("wrong"),[9]=VIEW("auth"),[11]=VIEW("derive")};
    assert(hirsel_core_os_run(&config,names,root) == 103 && !runs);
    names[1] = (hirsel_view)VIEW("kek");
    assert(!hirsel_core_os_run(&config,names,root) && runs == 1);
    struct stat st;
    assert(!stat("outside",&st) && st.st_size == 5 && !stat("demo.key",&st) && st.st_size == 32);
    puts(no_beneath ? "Dir openat2 ENOSYS, traversal refused" : "Dir read/write/stat, symlink, hardlink and traversal refusal passed");
    puts("Env snapshot, Secret wrap, MAC/verify/KDF/digest, last drop, publication grant identity, recipe and worker image digests passed");
}
