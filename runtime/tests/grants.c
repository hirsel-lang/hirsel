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
#define VIEW(s) {(const byte *)(s),sizeof(s)-1}
#define BUFFER(s) (HirselCoreBuffer){(byte *)(s),sizeof(s)-1,0}
static bool io_err(HirselCoreIoError e, uint8_t tag, uint32_t code) { return e.tag == tag && e.code == code; }
static byte compiler[32]={1}, checker[32]={2}, other[32]={3};
static unsigned runs;
static int no_beneath;
static byte unexpected(HirselCoreContext *ctx, const void *request, void *result) {
    (void)ctx; (void)request; (void)result;
    abort();
}
const HirselCorePublicationGrant __hirsel_publication_grant_v1 = {
    .grant={&hirsel_core_os_compiler_table,
        {0x41,0xcf,0x67,0x94,0xba,0x42,0x00,0xb8,0x39,0xc5,0x35,0x31,0x55,0x5f,0x0f,0x39,0x98,0xdf,0x4c,0xbb,0x01,0xa4,0xd5,0xcb,0x0b,0x94,0xe3,0xca,0x5e,0x23,0x94,0x7d},
        {0x84,0x98,0x3c,0x60,0xf7,0xda,0xad,0xc1,0xcb,0x86,0x98,0x62,0x1f,0x80,0x2c,0x0d,0x9f,0x9a,0x3c,0x3c,0x29,0x5c,0x81,0x07,0x48,0xfb,0x04,0x81,0x15,0xc1,0x86,0xec}},
    .compiler_id={1},.checker_id={2},.verify=unexpected
};
_Static_assert(sizeof(HirselCorePublicationRequest)==112,"publication request ABI");
_Static_assert(sizeof(HirselCorePublicationGrant)==144,"installed grant ABI");
_Static_assert(sizeof(HirselCoreNetRule)==88,"network rule stride");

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

// An unread item and the last holder of a Shared give up one hold on what the
// live arm holds: a listener, a Secret or nothing. A received item and the idle
// arms keep theirs.
static void handles_in_transit(HirselCoreContext *ctx, word net, word kdf) {
    static const word arms[] = {
        0, 8, 64UL << 32, 96,
        8, 4, 0, 0,
        0, 64 | 32UL << 32, 0, 0,
        16, 5, 0, 0,
    }, node[] = {0, 3, 0, 0};
    word direct[] = {24, (word)arms, 4}, shared[] = {8, (word)node, 1};
    HirselCoreBuffer salt = BUFFER(""), input = BUFFER("queued"), mac = BUFFER("mac");
    for (word i = 0; i < 15; i++) {
        word tag = i % 3;
        bool sent = i < 12, boxed = !sent || i / 3 % 2, read = i / 6;
        int fd = lowest_fd();
        word socket = hirsel_core_host_listen(ctx,net,0,0,0x7f000001,0,8,0).value;
        word key = hirsel_core_secret_derive_hmac_sha256(ctx,kdf,&salt,&input,&mac,0).value;
        assert(socket && key && lowest_fd() != fd);
        assert(hirsel_core_secret_share(ctx,key) == key);
        word item[3] = {tag, socket, key}, got[3] = {0};
        if (boxed) item[0] = (word)hirsel_core_shared_new(ctx,item,direct,24).node;
        assert(!boxed || item[0]);
        if (sent) {
            word *cross = boxed ? shared : direct;
            HirselCoreChannelNew c = hirsel_core_conn_new(ctx,1,0,cross,cross[0],0);
            assert(c.sender && c.receiver && !c.status);
            HirselCoreConnSend t = hirsel_core_conn_send(ctx,c.sender,item,0,false);
            assert(!t.kind && !t.status);
            if (read) assert(!hirsel_core_conn_receive(ctx,c.receiver,got,0,false).kind && !memcmp(got,item,cross[0]));
            assert(lowest_fd() != fd);
            hirsel_core_client_drop(ctx,c.sender);
            assert(!hirsel_core_inbox_drop(ctx,c.receiver));
        }
        if (read && boxed) {
            assert(hirsel_core_shared_share((void *)item[0]) == (void *)item[0]);
            hirsel_core_shared_release(ctx,(void *)item[0]);
            assert(lowest_fd() != fd);
            hirsel_core_shared_release(ctx,(void *)item[0]);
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

static void put(const char *path, const char *text) {
    int fd = open(path,O_CREAT|O_TRUNC|O_WRONLY,0600);
    assert(fd >= 0 && write(fd,text,strlen(text)) == (ssize_t)strlen(text) && !close(fd));
}

static word opened(HirselCoreContext *ctx, word dir, const char *name, byte mode) {
    HirselCoreBuffer path = {(byte *)name,strlen(name),0};
    HirselCoreHostOutcome r = hirsel_core_host_op(ctx,0,dir,&path,mode,0);
    assert(r.value && !r.error.tag);
    return r.value;
}

static void closed(HirselCoreContext *ctx, word file) { assert(!hirsel_core_host_op(ctx,3,file,NULL,0,0).error.tag); }

static void holds(const char *path, const char *want, size_t n) {
    char got[64];
    int fd = open(path,O_RDONLY);
    assert(fd >= 0 && read(fd,got,sizeof got) == (ssize_t)n && !memcmp(got,want,n) && !close(fd));
}

// The driver takes both lists from the compiler's lowering table, so an operation that
// compiled programs send and this archive does not serve fails here.
static void lowered_operations(HirselCoreContext *ctx, word rw, word ro) {
    static const byte entry[] = {DIR_ENTRY_OPS}, at[] = {HOST_AT_OPS};
    HirselCoreBuffer from = BUFFER("from"), to = BUFFER("to"), text = BUFFER("XY");
    byte bytes[8];
    put("scope/spare","");
    HirselCoreBuffer missing = BUFFER("absent");
    assert(io_err(hirsel_core_host_op(ctx,0,rw,&missing,8,0).error, 1, ENOENT));
    assert(access("scope/absent",F_OK) && errno == ENOENT);
    put("scope/from","contents");
    assert(io_err(hirsel_core_host_op(ctx,0,ro,&from,8,0).error, 2, 0));
    word patch = opened(ctx,rw,"from",8);
    HirselCoreBuffer readback = {bytes,0,sizeof bytes};
    assert(io_err(hirsel_core_host_at(ctx,37,patch,0,&readback,0).error, 2, 0));
    assert(hirsel_core_host_at(ctx,38,patch,1,&text,0).written == 2);
    closed(ctx,patch);
    holds("scope/from","cXYtents",8);
    word times[] = {2, (word)-1, 2, 1234567890987654321ULL};
    assert(io_err(hirsel_core_host_dir_entry(ctx,92,ro,&from,(void *)times,0).error, 2, 0));
    assert(!hirsel_core_host_dir_entry(ctx,92,rw,&from,(void *)times,0).error.tag);
    struct stat timed;
    assert(!stat("scope/from",&timed) && timed.st_atim.tv_sec == -1 && timed.st_atim.tv_nsec == 999999999);
    assert(timed.st_mtim.tv_sec == 1234567890 && timed.st_mtim.tv_nsec == 987654321);
    times[0] = 0;
    times[2] = 1;
    assert(!hirsel_core_host_dir_entry(ctx,92,rw,&from,(void *)times,0).error.tag);
    assert(!stat("scope/from",&timed) && timed.st_atim.tv_sec == -1 && timed.st_atim.tv_nsec == 999999999);
    assert(timed.st_mtim.tv_sec > 1234567890);
    word dest[] = {rw, (word)&to};
    assert(io_err(hirsel_core_host_dir_entry(ctx,93,ro,&from,(void *)dest,0).error, 2, 0));
    assert(access("scope/to",F_OK) && errno == ENOENT);
    dest[0] = ro;
    assert(io_err(hirsel_core_host_dir_entry(ctx,93,rw,&from,(void *)dest,0).error, 2, 0));
    dest[0] = rw;
    assert(!hirsel_core_host_dir_entry(ctx,93,rw,&from,(void *)dest,0).error.tag);
    struct stat a, b;
    assert(!stat("scope/from",&a) && !stat("scope/to",&b) && a.st_ino == b.st_ino && a.st_nlink == 2);
    assert(hirsel_core_host_dir_entry(ctx,93,rw,&from,(void *)dest,0).error.tag == 3);
    assert(!unlink("scope/to"));
    assert(!symlink("from","scope/sym"));
    HirselCoreBuffer sym = BUFFER("sym");
    assert(hirsel_core_host_dir_entry(ctx,93,rw,&sym,(void *)dest,0).error.tag == 2);
    assert(access("scope/to",F_OK) && errno == ENOENT && !unlink("scope/sym"));
    assert(!mkdir("scope/ebox",0700));
    put("scope/ebox/hold","lock");
    HirselCoreBuffer ebox = BUFFER("ebox");
    assert(io_err(hirsel_core_host_op(ctx,94,ro,&ebox,0,0).error, 2, 0));
    assert(io_err(hirsel_core_host_op(ctx,94,rw,&from,0,0).error, 2, ENOTDIR));
    holds("scope/from","cXYtents",8);
    assert(!symlink("ebox","scope/esym"));
    HirselCoreBuffer esym = BUFFER("esym");
    assert(io_err(hirsel_core_host_op(ctx,94,rw,&esym,0,0).error, 2, ENOTDIR));
    assert(!unlink("scope/esym"));
    HirselCoreHostOutcome held = hirsel_core_host_op(ctx,94,rw,&ebox,0,0);
    assert(!held.error.tag && held.value == 0);
    holds("scope/ebox/hold","lock",4);
    assert(!unlink("scope/ebox/hold"));
    HirselCoreHostOutcome gone = hirsel_core_host_op(ctx,94,rw,&ebox,0,0);
    assert(!gone.error.tag && gone.value == 1);
    assert(access("scope/ebox",F_OK) && errno == ENOENT);
    assert(io_err(hirsel_core_host_op(ctx,94,rw,&ebox,0,0).error, 1, ENOENT));
    for (size_t i=0;i<sizeof entry + sizeof at;i++) {
        bool second = i >= sizeof entry;
        byte op = second ? at[i - sizeof entry] : entry[i];
        HirselCoreBuffer into = {bytes,0,sizeof bytes};
        HirselCoreHostOutcome r = {0};
        put("scope/from","contents");
        word file = opened(ctx,rw,"from",4), shut = 0;
        if (second && op == 37) {
            r = hirsel_core_host_at(ctx,op,file,2,&into,0);
            shut = opened(ctx,rw,"spare",1);
            assert(io_err(hirsel_core_host_at(ctx,op,shut,0,&into,0).error, 2, 0));
        } else if (second && op == 38) {
            r = hirsel_core_host_at(ctx,op,file,2,&text,0);
            shut = opened(ctx,ro,"from",0);
            assert(io_err(hirsel_core_host_at(ctx,op,shut,0,&text,0).error, 2, 0));
        } else if (!second && op == 173) {
            r = hirsel_core_host_dir_entry(ctx,op,file,(void *)2,(void *)3,0);
            shut = opened(ctx,ro,"from",0);
            assert(io_err(hirsel_core_host_dir_entry(ctx,op,shut,NULL,(void *)1,0).error, 2, 0));
        } else if (!second && op == 178) {
            r = hirsel_core_host_dir_entry(ctx,op,file,(void *)2,(void *)3,0);
            shut = opened(ctx,ro,"from",0);
            assert(io_err(hirsel_core_host_dir_entry(ctx,op,shut,NULL,(void *)1,0).error, 2, 0));
        } else if (!second && (op == 14 || op == 95 || op == 214)) {
            assert(io_err(hirsel_core_host_dir_entry(ctx,op,ro,&from,&to,0).error, 2, 0));
            r = hirsel_core_host_dir_entry(ctx,op,rw,&from,&to,0);
            assert(access("scope/from",F_OK) && !rename("scope/to","scope/from"));
        } else if (!second && op == 92) {
            // Checked above.
            r.status = 0;
        } else if (!second && op == 93) {
            // Checked above.
            r.status = 0;
        } else if (!second && op == 82) {
            r = hirsel_core_host_dir_entry(ctx,op,file,NULL,NULL,0);
        } else if (!second && op == 81) {
            r = hirsel_core_host_dir_entry(ctx,op,ro,&from,NULL,0);
            shut = r.value;
        } else if (!second && op == 83) {
            assert(!symlink("from","scope/to"));
            r = hirsel_core_host_dir_entry(ctx,op,ro,&to,&into,0);
            assert(r.value == 4 && !memcmp(bytes,"from",4) && !unlink("scope/to"));
        } else if (!second && op == 84) {
            assert(io_err(hirsel_core_host_dir_entry(ctx,op,ro,&to,NULL,0).error, 2, 0));
            r = hirsel_core_host_dir_entry(ctx,op,rw,&to,NULL,0);
            shut = r.value;
            assert(!access("scope/to",X_OK) && !unlink("scope/to"));
        } else if (!second && op == 85) {
            assert(io_err(hirsel_core_host_dir_entry(ctx,op,ro,&to,&from,0).error, 2, 0));
            r = hirsel_core_host_dir_entry(ctx,op,rw,&to,&from,0);
            assert(readlink("scope/to",(char *)bytes,sizeof bytes) == 4 && !memcmp(bytes,"from",4) && !unlink("scope/to"));
        } else if (!second && op == 86) {
            HirselCoreBuffer here = BUFFER(".");
            r = hirsel_core_host_dir_entry(ctx,op,ro,&here,NULL,0);
        } else if (!second && op == 97) {
            // mkdir_mode is Direct-only, even for a writable directory.
            HirselCoreHostOutcome denied = hirsel_core_host_dir_entry(ctx,op,rw,&to,(void *)0700,0);
            assert(io_err(denied.error, 2, 0) && !denied.status);
            assert(access("scope/to",F_OK) && errno == ENOENT);
        } else if (!second && op == 100) {
            HirselCoreHostOutcome host = hirsel_core_host_dir_entry(ctx,op,rw,&into,NULL,0);
            assert(io_err(host.error, 2, 0) && !host.status && !host.written && !into.len);
        } else if (!second && op == 101) {
            const void *pid = (const void *)(uintptr_t)getpid();
            HirselCoreHostOutcome runs = hirsel_core_host_dir_entry(ctx,op,rw,pid,NULL,0);
            assert(io_err(runs.error, 2, 0) && !runs.status && !runs.value);
        } else if (!second && op >= 102 && op <= 104) {
            // Mappings are served by the Direct shells; the embedding archive has no fault handler.
            assert(io_err(hirsel_core_host_dir_entry(ctx,op,rw,&from,&into,0).error, 5, 0x40000005));
        } else if (!second && op == 246) {
            // exchanges() below checks this one.
            r.status = 0;
        } else if (!second && ((op >= 87 && op <= 91) || op == 96 || op >= 247)) {
            // Only the Direct shells serve these. An embedded program is refused.
            assert(io_err(hirsel_core_host_dir_entry(ctx,op,rw,&from,&into,0).error, 2, 0));
        } else {
            fprintf(stderr,"no case for lowered %s operation %u\n",second ? "host_at" : "host_dir_entry",op);
            abort();
        }
        if (r.error.tag || r.status) fprintf(stderr,"archive refuses lowered operation %u\n",op);
        assert(!r.error.tag && !r.status);
        closed(ctx,file);
        if (shut) closed(ctx,shut);
    }
    assert(!unlink("scope/from") && !unlink("scope/spare"));
}

static void positioned_files(HirselCoreContext *ctx, word rw) {
    byte bytes[8] = "ab";
    HirselCoreBuffer into = {bytes,2,sizeof bytes}, text = BUFFER("XY"), none = BUFFER("");
    put("scope/at","contents");
    word file = opened(ctx,rw,"at",4);
    assert(hirsel_core_host_at(ctx,37,file,5,&into,0).value == 3 && into.len == 5 && !memcmp(bytes,"abnts",5));
    assert(!hirsel_core_host_at(ctx,37,file,8,&into,0).value && into.len == 5);
    into.len = sizeof bytes;
    assert(io_err(hirsel_core_host_at(ctx,37,file,0,&into,0).error, 6, 0));
    assert(hirsel_core_host_at(ctx,38,file,1,&text,0).written == 2);
    assert(!hirsel_core_host_at(ctx,38,file,1,&none,0).error.tag);
    // None of these moved the cursor.
    into.len = 0;
    assert(hirsel_core_host_op(ctx,1,file,&into,0,0).value == 8 && !memcmp(bytes,"cXYtents",8));
    HirselCoreHostOutcome r = hirsel_core_host_dir_entry(ctx,173,file,(void *)2,(void *)3,0);
    assert(!r.error.tag && !r.value && !r.written);
    holds("scope/at","cX\0\0\0nts",8);
    struct stat st;
    assert(!hirsel_core_host_dir_entry(ctx,173,file,(void *)6,(void *)5000,0).error.tag);
    assert(!stat("scope/at",&st) && st.st_size == 5006);
    assert(io_err(hirsel_core_host_dir_entry(ctx,173,file,(void *)INT64_MAX,(void *)1,0).error, 5, EFBIG));
    assert(io_err(hirsel_core_host_dir_entry(ctx,178,file,(void *)INT64_MAX,(void *)1,0).error, 5, EFBIG));
    assert(!hirsel_core_host_dir_entry(ctx,178,file,(void *)4096,(void *)910,0).error.tag);
    closed(ctx,file);
    assert(io_err(hirsel_core_host_at(ctx,38,file,0,&text,0).error, 2, 0));
    // An append handle has no positioned access either way.
    file = opened(ctx,rw,"at",2);
    into.len = 0;
    assert(io_err(hirsel_core_host_at(ctx,37,file,0,&into,0).error, 2, 0));
    assert(io_err(hirsel_core_host_at(ctx,38,file,0,&text,0).error, 2, 0));
    assert(io_err(hirsel_core_host_dir_entry(ctx,173,file,NULL,(void *)1,0).error, 2, 0));
    closed(ctx,file);
    for (byte mode=5;mode<=6;mode++) {
        file = opened(ctx,rw,"at",mode);
        assert(!hirsel_core_host_dir_entry(ctx,173,file,NULL,(void *)4096,0).error.tag);
        r = hirsel_core_host_at(ctx,38,file,1,&text,0);
        if (mode == 5) assert(!r.error.tag && r.written == 2);
        else assert(io_err(r.error, 5, EINVAL) && !r.written);
        assert(!stat("scope/at",&st) && st.st_size == 4096);
        closed(ctx,file);
    }
    assert(!unlink("scope/at"));
}

static void renames(HirselCoreContext *ctx, word rw) {
    HirselCoreBuffer a=BUFFER("a"), b=BUFFER("b"), below=BUFFER("d/b"), out=BUFFER("alias/b"), up=BUFFER("../b"), hard=BUFFER("hard");
    put("scope/a","one");
    put("scope/b","two");
    assert(!mkdir("scope/d",0700));
    assert(hirsel_core_host_dir_entry(ctx,214,rw,&a,&b,0).error.tag == 3);
    assert(hirsel_core_host_dir_entry(ctx,95,rw,&a,&b,0).error.tag == 3);
    holds("scope/a","one",3);
    holds("scope/b","two",3);
    assert(!hirsel_core_host_dir_entry(ctx,95,rw,&a,&below,0).error.tag);
    holds("scope/d/b","one",3);
    assert(!hirsel_core_host_dir_entry(ctx,95,rw,&below,&a,0).error.tag);
    assert(!hirsel_core_host_dir_entry(ctx,14,rw,&a,&b,0).error.tag);
    holds("scope/b","one",3);
    assert(hirsel_core_host_dir_entry(ctx,14,rw,&a,&b,0).error.tag == 1);
    assert(!hirsel_core_host_dir_entry(ctx,14,rw,&b,&below,0).error.tag);
    byte rename_ops[3] = {14, 95, 214};
    for (int oi = 0; oi < 3; oi++) {
        byte op = rename_ops[oi];
        assert(io_err(hirsel_core_host_dir_entry(ctx,op,rw,&below,&up,0).error, 2, 0));
        assert(io_err(hirsel_core_host_dir_entry(ctx,op,rw,&below,NULL,0).error, 2, 0));
        assert(hirsel_core_host_dir_entry(ctx,op,rw,&below,&out,0).error.tag == 2);
        // A link to a secret's source file can be neither moved nor replaced.
        assert(hirsel_core_host_dir_entry(ctx,op,rw,&hard,&a,0).error.tag == 2);
        if (op == 95) assert(hirsel_core_host_dir_entry(ctx,op,rw,&below,&hard,0).error.tag == 3);
        else assert(hirsel_core_host_dir_entry(ctx,op,rw,&below,&hard,0).error.tag == 2);
    }
    assert(!access("scope/hard",F_OK));
    holds("scope/d/b","one",3);
    assert(!unlink("scope/d/b") && !rmdir("scope/d"));
}

// Only two different directories trade places.
static void exchanges(HirselCoreContext *ctx, word rw, word ro) {
    HirselCoreBuffer a=BUFFER("a"), b=BUFFER("b"), lost=BUFFER("lost"), refused[] = {BUFFER("file"),BUFFER("alias"),BUFFER("hard"),BUFFER("a")};
    assert(!mkdir("scope/a",0700) && !mkdir("scope/b",0700));
    put("scope/file","file");
    put("scope/a/in","a");
    assert(io_err(hirsel_core_host_dir_entry(ctx,246,ro,&a,&b,0).error, 2, 0));
    assert(!hirsel_core_host_dir_entry(ctx,246,rw,&a,&b,0).error.tag);
    holds("scope/b/in","a",1);
    assert(!hirsel_core_host_dir_entry(ctx,246,rw,&a,&b,0).error.tag);
    for (size_t i=0;i<sizeof refused/sizeof *refused;i++) {
        assert(io_err(hirsel_core_host_dir_entry(ctx,246,rw,&a,&refused[i],0).error, 2, 0));
        assert(io_err(hirsel_core_host_dir_entry(ctx,246,rw,&refused[i],&a,0).error, 2, 0));
        assert(hirsel_core_host_dir_entry(ctx,246,rw,&refused[i],&lost,0).error.tag == 1);
        assert(hirsel_core_host_dir_entry(ctx,246,rw,&lost,&refused[i],0).error.tag == 1);
    }
    holds("scope/a/in","a",1);
    holds("scope/file","file",4);
    assert(!unlink("scope/a/in") && !unlink("scope/file") && !rmdir("scope/a") && !rmdir("scope/b"));
}

// A directory of mode 0111 can be searched but not listed.
static void search_only(HirselCoreContext *ctx, word rw, word ro) {
    HirselCoreBuffer shut=BUFFER("shut"), file=BUFFER("file"), below=BUFFER("shut/sub/new"), sub=BUFFER("sub");
    HirselCoreBuffer moved=BUFFER("shut/sub/moved"), up=BUFFER(".."), door=BUFFER("door"), dot=BUFFER(".");
    assert(!mkdir("scope/shut",0700) && !mkdir("scope/shut/sub",0700) && !symlink("../../outside","scope/shut/door"));
    int fd = open("scope/shut/file",O_CREAT|O_EXCL|O_WRONLY,0600);
    assert(fd >= 0 && !close(fd));
    assert(!hirsel_core_host_op(ctx,17,hirsel_core_host_op(ctx,43,rw,&shut,0,0).value,NULL,0,0).error.tag);
    assert(!chmod("scope/shut",0111));
    for (int i=0;i<2;i++) {
        word view = i ? ro : rw, child = hirsel_core_host_op(ctx,43,view,&shut,0,0).value;
        assert(child && hirsel_core_host_stat(ctx,46,child,&file,0,0).inode);
        assert(!hirsel_core_host_op(ctx,43,child,&sub,0,0).error.tag);
        assert(hirsel_core_host_op(ctx,43,child,&up,0,0).error.tag && hirsel_core_host_op(ctx,43,child,&door,0,0).error.tag);
        // Root may list any directory.
        if (geteuid()) {
            assert(io_err(hirsel_core_host_op(ctx,44,view,&shut,0,0).error, 2, EACCES));
            assert(io_err(hirsel_core_host_op(ctx,44,child,NULL,0,0).error, 2, EACCES));
            assert(io_err(hirsel_core_host_op(ctx,17,child,NULL,0,0).error, 2, EACCES));
            assert(io_err(hirsel_core_host_dir_entry(ctx,86,child,&dot,NULL,0).error, 2, EACCES));
        }
    }
    assert(!hirsel_core_host_op(ctx,6,rw,&below,0,0).error.tag);
    assert(!hirsel_core_host_dir_entry(ctx,214,rw,&below,&moved,0).error.tag);
    assert(!hirsel_core_host_op(ctx,9,rw,&moved,0,0).error.tag);
    assert(!chmod("scope/shut",0700) && !hirsel_core_host_op(ctx,9,rw,&shut,0,0).error.tag);
}

static void remove_trees(HirselCoreContext *ctx, word dir) {
    int fd = lowest_fd();
    struct stat st;
    HirselCoreBuffer deep = BUFFER("deep"), race = BUFFER("race");
    nest("deep",600);
    struct rlimit saved, few;
    assert(!getrlimit(RLIMIT_NOFILE,&saved));
    few = saved;
    few.rlim_cur = fd + 300;
    assert(!setrlimit(RLIMIT_NOFILE,&few));
    assert(io_err(hirsel_core_host_op(ctx,9,dir,&deep,0,0).error, 5, EMFILE));
    assert(lowest_fd() == fd && !setrlimit(RLIMIT_NOFILE,&saved));
    assert(!hirsel_core_host_op(ctx,9,dir,&deep,0,0).error.tag);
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
        HirselCoreBuffer lure = BUFFER("lure");
        if (!lstat("scope/race",&st)) assert(!hirsel_core_host_op(ctx,9,dir,&race,0,0).error.tag);
        if (!lstat("scope/lure",&st)) assert(!hirsel_core_host_op(ctx,9,dir,&lure,0,0).error.tag);
    }
    assert(!stat("victim/keep",&st));
}

static byte root(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    (void)out;
    runs++;
    const word *g = cfg->grants;
    assert(cfg->grants_len == 12);
    assert(!setenv("DEMO","changed",1));
    HirselCoreBuffer key = BUFFER("DEMO");
    HirselCoreHostOutcome get = hirsel_core_env_get(ctx,g[0],&key,0);
    assert(get.value && !get.error.tag);
    HirselCoreBuffer *value = (void *)get.value;
    assert(value->len == 7 && !memcmp(value->data,"allowed",7) && !value->capacity);
    assert(hirsel_core_env_get_bytes(ctx,g[0],&key,0).value == get.value);
    assert(hirsel_core_env_get(ctx,g[1],&key,0).error.tag);
    assert(hirsel_core_env_get_bytes(ctx,g[1],&key,0).error.tag);
    key = BUFFER("DEMO_PRIVATE");
    assert(io_err(hirsel_core_env_get(ctx,g[0],&key,0).error, 1, 0));
    assert(io_err(hirsel_core_env_get_bytes(ctx,g[0],&key,0).error, 1, 0));
    HirselCoreBuffer unset[] = {BUFFER("ABSENT"),BUFFER("D"),BUFFER("DEM"),BUFFER("DEMOS"),BUFFER("OMED")};
    for (unsigned i=0;i<sizeof unset/sizeof *unset;i++) {
        get = hirsel_core_env_get(ctx,g[0],&unset[i],0);
        assert(!get.error.tag && !get.value);
        get = hirsel_core_env_get_bytes(ctx,g[0],&unset[i],0);
        assert(!get.error.tag && !get.value);
    }
    HirselCoreBuffer uncovered[] = {BUFFER(""),BUFFER("DE"),BUFFER("DEMOSS"),BUFFER("DEMO,D"),BUFFER("DEMO=")};
    for (unsigned i=0;i<sizeof uncovered/sizeof *uncovered;i++) {
        assert(io_err(hirsel_core_env_get(ctx,g[0],&uncovered[i],0).error, 1, 0));
        assert(io_err(hirsel_core_env_get_bytes(ctx,g[0],&uncovered[i],0).error, 1, 0));
    }
    assert(hirsel_core_env_len(ctx,g[0],0).value == 2);
    value = (void *)hirsel_core_env_name(ctx,g[0],0,0).value;
    assert(value && value->len == 4 && !memcmp(value->data,"DEMO",4));
    HirselCoreBuffer raw_key = BUFFER("RAW_DEMO");
    get = hirsel_core_env_get(ctx,g[0],&raw_key,0);
    assert(get.error.tag == 2 && !get.value);
    get = hirsel_core_env_get_bytes(ctx,g[0],&raw_key,0);
    assert(!get.error.tag && get.value);
    value = (void *)get.value;
    assert(value->len == 1 && value->data[0] == 0xff && !value->capacity);
    value = (void *)hirsel_core_env_name(ctx,g[0],1,0).value;
    assert(value && value->len == 8 && !memcmp(value->data,"RAW_DEMO",8));
    byte bytes[128] = {0};
    HirselCoreBuffer buffer = {bytes,0,sizeof bytes};
    assert(hirsel_core_secret_wrap(ctx,g[0],g[1],&buffer,0).error.tag && !buffer.len);
    buffer.capacity=88;
    assert(hirsel_core_secret_wrap(ctx,g[1],g[1],&buffer,0).error.tag && !buffer.len);
    buffer.capacity=128;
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
    assert(hirsel_core_secret_wrap(ctx,g[1],g[1],&buffer,0).error.tag && !buffer.len);
    static const byte expected[32] = {
        0xb0,0x34,0x4c,0x61,0xd8,0xdb,0x38,0x53,0x5c,0xa8,0xaf,0xce,0xaf,0x0b,0xf1,0x2b,
        0x88,0x1d,0xc2,0x00,0xc9,0x83,0x3d,0xa7,0x26,0xe9,0x37,0x6c,0x2e,0x32,0xcf,0xf7
    };
    HirselCoreBuffer message = BUFFER("Hi There");
    assert(hirsel_core_secret_wrap(ctx,g[9],g[9],&buffer,0).error.tag && !buffer.len);
    assert(!hirsel_core_secret_hmac_sha256(ctx,g[9],&message,bytes,0).error.tag && !memcmp(bytes,expected,32));
    HirselCoreBuffer tag={bytes,32,0}, mac=BUFFER("mac"), wrap=BUFFER("wrap"), empty=BUFFER("");
    assert(hirsel_core_secret_verify_hmac_sha256(ctx,g[9],&message,&tag,0).value == 1);
    bytes[31] ^= 1;
    assert(!hirsel_core_secret_verify_hmac_sha256(ctx,g[9],&message,&tag,0).value);
    assert(hirsel_core_secret_hmac_sha256(ctx,g[11],&message,bytes,0).error.tag);
    assert(hirsel_core_secret_derive_hmac_sha256(ctx,g[9],&empty,&message,&mac,0).error.tag);
    assert(hirsel_core_secret_derive_hmac_sha256(ctx,g[11],&empty,&message,&wrap,0).error.tag);
    word child=hirsel_core_secret_derive_hmac_sha256(ctx,g[11],&empty,&message,&mac,0).value;
    assert(child && !hirsel_core_secret_hmac_sha256(ctx,child,&message,bytes,0).error.tag);
    hirsel_core_secret_drop(ctx,child);
    assert(!hirsel_core_secret_share(ctx,child));
    child=hirsel_core_secret_derive_digest(ctx,g[11],1,&message,0,&empty,&mac,0).value;
    assert(child && !hirsel_core_secret_hmac_sha256(ctx,child,&message,bytes,0).error.tag);
    hirsel_core_secret_drop(ctx,child);
    assert(hirsel_core_host_clock(ctx,11,g[3],NULL,0,0).value);
    assert(hirsel_core_host_io(ctx,18,g[3],&buffer,0,0).error.tag && !buffer.len);
    assert(!hirsel_core_host_io(ctx,18,g[4],&buffer,0,0).error.tag && buffer.len == sizeof bytes);
    assert(hirsel_core_host_listen(ctx,g[4],0,0,0x7f000001,0,8,0).error.tag);
    assert(hirsel_core_host_listen(ctx,g[5],0,0,0x7f000002,0,8,0).error.tag);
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
    HirselCoreBuffer path = BUFFER("data");
    HirselCoreHostOutcome opened = hirsel_core_host_op(ctx,0,g[2],&path,1,0);
    if (no_beneath) {
        assert(!opened.value && io_err(opened.error, 5, 38));
        opened = hirsel_core_host_dir_entry(ctx,81,g[2],&path,NULL,0);
        assert(!opened.value && io_err(opened.error, 5, 38));
    } else {
    assert(opened.value && !opened.error.tag);
    word file = opened.value;
    HirselCoreBuffer write_buf = BUFFER("contents");
    assert(hirsel_core_host_op(ctx,2,file,&write_buf,0,0).written == 8);
    assert(!hirsel_core_host_op(ctx,3,file,NULL,0,0).error.tag);
    assert(hirsel_core_host_op(ctx,2,file,&write_buf,0,0).error.tag);
    HirselCoreBuffer fresh = BUFFER("fresh");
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
    HirselCoreHostOutcome cut = hirsel_core_host_op(ctx,2,file,&write_buf,0,0);
    assert(!setrlimit(RLIMIT_FSIZE,&all));
    assert(io_err(cut.error, 5, 27) && cut.written == 5 && !cut.value && !cut.status);
    assert(!stat("scope/fresh",&made) && made.st_size == 5);
    assert(!hirsel_core_host_op(ctx,3,file,NULL,0,0).error.tag);
    for (byte mode = 5; mode <= 6; mode++) {
        assert(hirsel_core_host_op(ctx,0,g[8],&fresh,mode,0).error.tag);
        file = hirsel_core_host_op(ctx,0,g[2],&fresh,mode,0).value;
        assert(file && !stat("scope/fresh",&made) && !made.st_size);
        assert(hirsel_core_host_op(ctx,2,file,&write_buf,0,0).written == 8);
        assert(!stat("scope/fresh",&made) && made.st_size == 8);
        assert(!hirsel_core_host_op(ctx,3,file,NULL,0,0).error.tag);
    }
    assert(io_err(hirsel_core_host_op(ctx,0,g[8],&fresh,7,0).error, 5, 0x40000001u));
    assert(io_err(hirsel_core_host_op(ctx,0,g[2],&fresh,9,0).error, 2, 0));
    assert(!unlink("scope/fresh"));
    assert(hirsel_core_host_op(ctx,0,g[8],&fresh,7,0).error.tag == 1);
    HirselCoreStatOutcome stat = hirsel_core_host_stat(ctx,46,g[2],&path,0,0);
    assert(stat.outcome.value == 8 && stat.inode && !stat.outcome.kind);
    assert(hirsel_core_host_op(ctx,0,g[8],&path,1,0).error.tag);
    file = hirsel_core_host_op(ctx,0,g[8],&path,0,0).value;
    assert(file && hirsel_core_host_stat(ctx,47,file,NULL,0,0).inode == stat.inode);
    buffer.len = 0;
    assert(hirsel_core_host_op(ctx,1,file,&buffer,0,0).value == 8);
    assert(buffer.len == 8 && !memcmp(bytes,"contents",8));
    assert(!hirsel_core_host_op(ctx,3,file,NULL,0,0).error.tag);
    HirselCoreBuffer exe=BUFFER("tool"), link=BUFFER("tool-link"), bad=BUFFER("a/b");
    assert(hirsel_core_host_dir_entry(ctx,84,g[8],&exe,NULL,0).error.tag);
    assert(hirsel_core_host_dir_entry(ctx,84,g[2],&bad,NULL,0).error.tag);
    file = hirsel_core_host_dir_entry(ctx,84,g[2],&exe,NULL,0).value;
    assert(file && hirsel_core_host_dir_entry(ctx,82,file,NULL,NULL,0).value == 1);
    assert(hirsel_core_host_dir_entry(ctx,84,g[2],&exe,NULL,0).error.tag);
    assert(!hirsel_core_host_op(ctx,3,file,NULL,0,0).error.tag);
    file = hirsel_core_host_dir_entry(ctx,81,g[8],&exe,NULL,0).value;
    assert(file && !hirsel_core_host_op(ctx,3,file,NULL,0,0).error.tag);
    assert(!hirsel_core_host_dir_entry(ctx,85,g[2],&link,&exe,0).error.tag);
    buffer.len=1; buffer.capacity=4; bytes[1]=7;
    assert(io_err(hirsel_core_host_dir_entry(ctx,83,g[8],&link,&buffer,0).error, 6, 0));
    assert(buffer.len == 1 && bytes[1] == 7);
    buffer.capacity=sizeof bytes;
    assert(hirsel_core_host_dir_entry(ctx,83,g[8],&link,&buffer,0).value == 4);
    assert(buffer.len == 5 && !memcmp(bytes+1,"tool",4));
    HirselCoreBuffer sub=BUFFER("sub"), renamed=BUFFER("renamed");
    assert(!hirsel_core_host_op(ctx,6,g[2],&sub,0,0).error.tag);
    assert(hirsel_core_host_dir_entry(ctx,214,g[2],&sub,&exe,0).error.tag);
    assert(!hirsel_core_host_dir_entry(ctx,214,g[2],&sub,&renamed,0).error.tag);
    word listing = hirsel_core_host_op(ctx,44,g[8],NULL,0,0).value;
    byte page[4096];
    HirselCoreBuffer entries={page,0,sizeof page};
    assert(listing && hirsel_core_host_op(ctx,45,listing,&entries,0,0).value == 6);
    assert(!hirsel_core_host_op(ctx,48,listing,NULL,0,0).error.tag);
    assert(hirsel_core_host_op(ctx,45,listing,&entries,0,0).error.tag);
    HirselCoreBuffer nested=BUFFER("renamed/inner"), escaped=BUFFER("alias/inner");
    assert(hirsel_core_host_op(ctx,6,g[2],&escaped,0,0).error.tag);
    assert(!hirsel_core_host_op(ctx,6,g[2],&nested,0,0).error.tag);
    // A regular open follows no link in its path, even one that stays inside.
    assert(!symlink("renamed/inner","scope/through") && !linkat(AT_FDCWD,"scope/tool",AT_FDCWD,"scope/renamed/inner/tool",0));
    HirselCoreBuffer plain=BUFFER("renamed/inner/tool"), linked=BUFFER("through/tool"), above=BUFFER("renamed/../tool");
    HirselCoreBuffer lost=BUFFER("renamed/none/tool"), folder=BUFFER("renamed/inner"), outside=BUFFER("alias/data");
    byte deep[4096];
    for (size_t i=0;i<sizeof deep;i++) deep[i] = i % 2 && i + 1 < sizeof deep ? '/' : 'n';
    HirselCoreBuffer longest={deep,4095,0}, over={deep,4096,0};
    int lowest = lowest_fd();
    for (int i=0;i<2;i++) {
        word from = g[i ? 8 : 2];
        file = hirsel_core_host_dir_entry(ctx,81,from,&plain,NULL,0).value;
        assert(file && !hirsel_core_host_op(ctx,3,file,NULL,0,0).error.tag);
        file = hirsel_core_host_op(ctx,0,from,&linked,0,0).value;
        assert(file && !hirsel_core_host_op(ctx,3,file,NULL,0,0).error.tag);
        HirselCoreBuffer *refused[] = {&linked,&outside,&above,&folder,&link};
        for (size_t j=0;j<sizeof refused/sizeof *refused;j++)
            assert(hirsel_core_host_dir_entry(ctx,81,from,refused[j],NULL,0).error.tag == 2);
        assert(hirsel_core_host_dir_entry(ctx,81,from,&lost,NULL,0).error.tag == 1);
        assert(hirsel_core_host_dir_entry(ctx,81,from,&longest,NULL,0).error.tag == 1);
        assert(io_err(hirsel_core_host_dir_entry(ctx,81,from,&over,NULL,0).error, 5, 36));
    }
    assert(lowest_fd() == lowest && !unlink("scope/through") && !unlink("scope/renamed/inner/tool"));
    // A plain open follows a last link that stays inside, and ReadDevice reports what it names.
    assert(!symlink("gone","scope/lost"));
    HirselCoreBuffer dangling=BUFFER("lost"), leaving=BUFFER("alias");
    file = hirsel_core_host_op(ctx,0,g[8],&link,0,0).value;
    assert(file && !hirsel_core_host_op(ctx,3,file,NULL,0,0).error.tag);
    assert(io_err(hirsel_core_host_op(ctx,0,g[8],&link,7,0).error,5,0x40000001u));
    for (byte mode = 0; mode <= 8; mode++)
        assert(hirsel_core_host_op(ctx,0,g[2],&leaving,mode,0).error.tag == (mode == 3 ? 3 : 2));
    assert(hirsel_core_host_op(ctx,0,g[2],&dangling,0,0).error.tag == 1);
    assert(hirsel_core_host_op(ctx,0,g[2],&dangling,3,0).error.tag == 3);
    assert(lowest_fd() == lowest && !unlink("scope/lost"));
    HirselCoreBuffer nested_link=BUFFER("renamed/inner/link");
    assert(!hirsel_core_host_dir_entry(ctx,14,g[2],&link,&nested_link,0).error.tag);
    assert(hirsel_core_host_op(ctx,9,g[8],&renamed,0,0).error.tag);
    assert(!hirsel_core_host_op(ctx,9,g[2],&renamed,0,0).error.tag);
    assert(hirsel_core_host_stat(ctx,46,g[2],&exe,0,0).inode);
    assert(hirsel_core_host_stat(ctx,46,g[2],&renamed,0,0).outcome.error.tag);
    remove_trees(ctx,g[2]);
    search_only(ctx,g[2],g[8]);
    lowered_operations(ctx,g[2],g[8]);
    positioned_files(ctx,g[2]);
    renames(ctx,g[2]);
    exchanges(ctx,g[2],g[8]);

    }
    HirselCoreBuffer denied[] = {BUFFER("../outside"),BUFFER("/outside"),BUFFER("alias"),BUFFER("hard"),BUFFER("data\0suffix")};
    for (size_t i=0;i<sizeof denied/sizeof *denied;i++) {
        assert(hirsel_core_host_op(ctx,0,g[2],&denied[i],1,0).error.tag);
        HirselCoreStatOutcome named = hirsel_core_host_stat(ctx,46,g[2],&denied[i],0,0);
        if (i == 2 && !no_beneath) assert(!named.outcome.error.tag && named.outcome.kind == 2 && named.outcome.value == 10);
        else assert(named.outcome.error.tag);
    }
    HirselCoreBuffer source=BUFFER("source"), guest=BUFFER("guest");
    const HirselCorePublicationGrant *installed=&__hirsel_publication_grant_v1;
    HirselCorePublicationGrant copy=*installed;
    byte data[49] = "HIRRECIP\0\021\0\025\0";
    HirselCoreBuffer recipe = {data,sizeof data,0};
    HirselCorePublicationRequest request = {.kind=3,.recipe_bytes=sizeof data,.digest={
        0xa7,0x5c,0xad,0x50,0xcd,0xed,0xb8,0xa5,0xd9,0xd1,0x0c,0xa1,0x3c,0x0e,0x8d,0xd0,0x45,0x9b,0x68,0x58,0x73,0xd1,0x27,0x27,0x42,0xed,0x80,0xeb,0x2f,0xb2,0x77,0xda}};
#define CALL(c,i,p,a,b) (request.compiler=(c),request.input=(i),hirsel_core_publication_receive(ctx,p,a,b,&request,&recipe,0))
    assert(CALL(g[6],g[10],installed,compiler,checker).error.tag);
    assert(CALL(g[7],g[6],installed,compiler,checker).error.tag);
    assert(CALL(g[7],g[10],&copy,compiler,checker).error.tag);
    assert(CALL(g[7],g[10],installed,other,checker).error.tag);
    assert(CALL(g[7],g[10],installed,compiler,other).error.tag);
    data[48] ^= 1;
    assert(CALL(g[7],g[10],installed,compiler,checker).error.tag);
    data[48] ^= 1;
    request.recipe_bytes--;
    assert(CALL(g[7],g[10],installed,compiler,checker).error.tag);
    request.recipe_bytes++;
    assert(CALL(g[7],g[10],installed,compiler,checker).value == 1);
    assert(hirsel_core_compiler_verify_image(ctx,g[7],false,&source).value == 1);
    assert(hirsel_core_compiler_verify_image(ctx,g[7],true,&guest).value == 1);
    assert(hirsel_core_compiler_verify_image(ctx,g[7],false,&guest).error.tag);
    assert(hirsel_core_compiler_verify_image(ctx,g[6],true,&guest).error.tag);
    return 0;
}

static unsigned keyed, skip;
static byte sourced(HirselCoreContext *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    (void)out;
    keyed++;
    const word *g = cfg->grants;
    byte tags[2][32];
    HirselCoreBuffer message = BUFFER("Hi There");
    for (int i=0;i<2;i++) assert(!hirsel_core_secret_hmac_sha256(ctx,g[skip+i],&message,tags[i],0).error.tag);
    assert(!memcmp(tags[0],tags[1],32));
    return 0;
}

// The value.key file holds what each source must give.
static void sources(void) {
    HirselCoreEntryRequirement grants[] = {{11,0},{11,1},{7,0}};
    HirselCoreEntryRequirement first[] = {{7,0},{11,0},{11,1}};
    HirselCoreView secret[][3] = {{VIEW("plain"),VIEW("file:value.key"),VIEW("mac")},{VIEW("held"),VIEW("env:ROOT"),VIEW("mac")}};
    HirselCoreOsConfig config = {.root_limit=1048576,.grant_mask=0x80,.parameters=grants,.parameters_len=3,
        .secret_grants=secret,.secret_grants_len=2,.env_patterns=VIEW("DEMO,ROO,ROOTS")};
#define RUN() hirsel_core_os_run(&config,NULL,sourced)
    put("value.key"," a='b'#\t");
    assert(!setenv("ROOT"," a='b'#\t",1) && !RUN() && keyed == 1);
    HirselCoreView covering[] = {VIEW("ROOT"),VIEW("DEMO,ROOT"),VIEW("ROOT,DEMO"),VIEW("RO*"),VIEW("*")};
    for (unsigned i=0;i<sizeof covering/sizeof *covering;i++) {
        config.env_patterns = covering[i];
        config.parameters = grants;
        assert(RUN() == 103);
        config.parameters = first;
        assert(RUN() == 103);
    }
    config.parameters = grants;
    config.env_patterns = (HirselCoreView)VIEW("DEMO");
    assert(!setenv("ROOT","",1) && RUN() == 103 && !unsetenv("ROOT") && RUN() == 103 && keyed == 1);
    secret[1][1] = (HirselCoreView)VIEW("dotenv:a#b.env#KEY");
    put("a#b.env","# note\r\nB=1\nKEY=' a='b'#\t'\n");
    assert(RUN() == 103);
    put("a#b.env","# note\r\nB=1\nKEY= a='b'#\t\n");
    assert(!RUN() && keyed == 2);
    assert(!chmod("a#b.env",0644) && RUN() == 103 && !chmod("a#b.env",0600));
    HirselCoreView dirs[] = {VIEW("\0ro:.")};
    HirselCoreEntryRequirement rooted[] = {{0,0},{11,0},{11,1},{7,0}};
    assert(!mkdir("apart",0700));
    config.directories = dirs;
    config.directories_len = 1;
    config.parameters = rooted;
    config.parameters_len = 4;
    secret[0][1] = (HirselCoreView)VIEW("env:ROOT");
    assert(!setenv("ROOT"," a='b'#\t",1) && RUN() == 103);
    dirs[0] = (HirselCoreView)VIEW("\0ro:apart");
    skip = 1;
    assert(!RUN() && keyed == 3);
    // Both sources are variables, so no source file lies under a refused root.
    HirselCoreView dotenv = secret[1][1];
    secret[1][1] = secret[0][1];
    assert(!symlink("/proc","system"));
    HirselCoreView shown[] = {VIEW("/"),VIEW("\0ro:/"),VIEW("/proc/.."),VIEW("/proc"),VIEW("\0ro:/proc/self/."),VIEW("\0ro:system/.")};
    for (unsigned i=0;i<sizeof shown/sizeof *shown;i++) {
        dirs[0] = shown[i];
        assert(RUN() == 103);
    }
    dirs[0] = (HirselCoreView)VIEW("\0ro:apart");
    assert(!RUN() && keyed == 4 && !unsetenv("ROOT"));
    secret[0][1] = (HirselCoreView)VIEW("file:value.key");
    secret[1][1] = dotenv;
    dirs[0] = (HirselCoreView)VIEW("\0ro:system/.");
    assert(!RUN() && keyed == 5 && !unlink("system"));
    config.directories_len = 0;
    config.parameters = grants;
    config.parameters_len = 3;
    static const char *const malformed[] = {"env:","env:1A","env:A-B","dotenv:a#","dotenv:#KEY","dotenv:KEY","dotenv:a#1"};
    for (unsigned i=0;i<sizeof malformed/sizeof *malformed;i++) {
        secret[1][1] = (HirselCoreView){(const byte *)malformed[i],strlen(malformed[i])};
        assert(RUN() == 103);
    }
    assert(!rmdir("apart") && !unlink("a#b.env") && !unlink("value.key"));
}

int main(void) {
    sources();
    no_beneath = missing_openat2();
    HirselCoreEntryRequirement grants[] = {{7,0},{11,0},{0,0},{2,0},{3,0},{1,0},{9,0},{15,0},{0,1},{11,1},{6,0},{11,2}};
    HirselCoreView dirs[] = {VIEW("scope"),VIEW("\0ro:scope")};
    HirselCoreView secret[][3] = {{VIEW("kek"),VIEW("file:demo.key"),VIEW("wrap")},{VIEW("auth"),VIEW("file:auth.key"),VIEW("mac")},
        {VIEW("derive"),VIEW("file:auth.key"),VIEW("verify kdf digest")}};
    HirselCoreNetRule rule = {.ip={.kind=HIRSEL_CORE_NET_LISTEN,.lo=0x7f000001,.bits=32,.last=65535}};
    HirselCoreOsConfig config = {.root_limit=1048576,.directories=dirs,.directories_len=2,
        .grant_mask=0x82ce,.parameters=grants,.parameters_len=12,.net_rules=&rule,.net_rules_len=1,
        .secret_grants=secret,.secret_grants_len=3,
        .env_patterns=VIEW("OMED,DEMOS,DEMO,D,DEM,ABSENT,RAW_DEMO"),.compiler_ops=&__hirsel_publication_grant_v1.grant};
    assert(!mkdir("scope",0700) && !symlink("../outside","scope/alias"));
    byte auth[20];
    memset(auth,0x0b,sizeof auth);
    int source = open("auth.key",O_CREAT|O_EXCL|O_WRONLY,0600);
    assert(source >= 0 && write(source,auth,sizeof auth) == sizeof auth && !close(source));
    int fd = open("outside",O_CREAT|O_EXCL|O_WRONLY,0600);
    assert(fd >= 0 && write(fd,"saved",5) == 5 && !close(fd));
    assert(!setenv("DEMO","allowed",1) && !setenv("DEMO_PRIVATE","hidden",1) && !setenv("RAW_DEMO","\xff",1) && !unsetenv("ABSENT"));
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
    HirselCoreView patterns = config.env_patterns;
    config.env_patterns = (HirselCoreView)VIEW("LD_PRELOAD");
    REFUSED();
    config.env_patterns = patterns;
    // Secrets come first in the row order, and the roots that hold them last.
    fd = open("scope/in.key",O_CREAT|O_EXCL|O_WRONLY,0600);
    assert(fd >= 0 && write(fd,sample,32) == 32 && !close(fd) && !symlink("scope","link"));
    HirselCoreView saved = secret[2][1];
    secret[2][1] = (HirselCoreView)VIEW("file:scope/in.key");
    REFUSED();
    secret[2][1] = (HirselCoreView)VIEW("file:link/in.key");
    REFUSED();
    secret[2][1] = saved;
    dirs[1] = (HirselCoreView)VIEW("\0ro:.");
    REFUSED();
    dirs[1] = (HirselCoreView)VIEW("\0ro:/");
    REFUSED();
    dirs[1] = (HirselCoreView)VIEW("\0ro:scope");
    assert(!unlink("scope/in.key") && !unlink("link"));
    HirselCoreView names[12] = {[1]=VIEW("wrong"),[9]=VIEW("auth"),[11]=VIEW("derive")};
    assert(hirsel_core_os_run(&config,names,root) == 103 && !runs);
    names[1] = (HirselCoreView)VIEW("kek");
    assert(!hirsel_core_os_run(&config,names,root) && runs == 1);
    struct stat st;
    assert(!stat("outside",&st) && st.st_size == 5 && !stat("demo.key",&st) && st.st_size == 32);
    puts(no_beneath ? "Dir openat2 ENOSYS, traversal refused" : "Dir read/write/stat, symlink, hardlink and traversal refusal passed");
    puts("Env snapshot, Secret wrap, MAC/verify/KDF/digest, last drop, publication grant identity, recipe and worker image digests passed");
}
