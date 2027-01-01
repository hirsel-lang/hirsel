#define _GNU_SOURCE
#include <assert.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <sched.h>
#include <signal.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
#include <linux/capability.h>
#include <sys/personality.h>
#include <sys/syscall.h>
#include "../../tests/openat2.h"

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef uint8_t (*Body)(Word, Word *, Word *);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { Word size, align, logical, clean; } Value;
typedef struct { Value input, result; } Layout;
typedef struct { Word task, available; uint8_t status; } Spawn;
typedef struct { uint8_t kind; Word causes; uint8_t status; } Join;
typedef struct { void *data; Word len, cap; } Buffer;
typedef struct { Outcome outcome; Word input, output, err; } Process;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern uint8_t hirsel_core_os_run_unthreaded(Word *, Word, Entry);
extern Spawn hirsel_core_spawn(Word, Word, Word, Word *, Body, Layout, Word);
extern Join hirsel_core_join(Word, Word, Word *, Word);
extern void hirsel_core_causes_drop(Word);
extern bool hirsel_core_direct_yield(Word);
extern void hirsel_core_drop_call(Word, Word);
extern void hirsel_core_cancel(Word, Word);
extern Outcome hirsel_core_provide_exec(Word, Word, Word);
extern Outcome hirsel_core_provide_clock(Word, Word, Word, Word);
extern Outcome hirsel_core_clock_advance_to(Word, Word, Word, Word);
extern Outcome hirsel_core_port_next(Word, Word, Word);
extern Outcome hirsel_core_call_word(Word, Word, Word, Word);
extern Outcome hirsel_core_call_payload(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_port_fill(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_port_reply(Word, Word, Word, Word, Word, Word, Word, Word, Word, Word, Word);
extern Process hirsel_core_exec_spawn(Word, Word, Buffer *, Buffer *, Buffer *, Buffer *, Buffer *,
                                     uint8_t, uint16_t, uint16_t, Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word, uint8_t, Word);
extern Outcome hirsel_core_exec_signal(Word, Word, uint8_t, Word);
extern Outcome hirsel_core_exec_wait(Word, Word, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_host_send_pair(Word, Word, Buffer *, Buffer *, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_host_recv_ready(Word, Word, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_host_recv_bounded(Word, Word, Buffer *, Word, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_net_join(Word, Word, Word, Word);
extern void hirsel_core_socket_drop(Word, Word);
extern void hirsel_core_media_drop(Word, Word);

static Word ok(Outcome r) {
    assert(!r.error && !r.status);
    return r.value;
}

static Buffer text(char *s) { return (Buffer){s, strlen(s), 0}; }

static Word start(Word ctx, Body body, Word arg) {
    Value word = {8,8,8,0};
    Spawn s = hirsel_core_spawn(ctx, 10, 65536, &arg, body, (Layout){word,word}, 0);
    assert(s.task && !s.status);
    return s.task;
}

static Word join(Word ctx, Word task, bool failed) {
    Word value = 0;
    Join j = hirsel_core_join(ctx, task, &value, 0);
    assert(!j.status && j.kind == failed);
    if (failed) { assert(j.causes); hirsel_core_causes_drop(j.causes); }
    return value;
}

static Process native(Word ctx, char *name, char *arg, char *key, char *dir, char *path, unsigned mask) {
    Buffer prog = text(name), value = text(arg), args = {&value,1,1};
    Buffer pair[] = {text(key),text("granted")}, env = {pair,1,1};
    Buffer label = text(dir), sub = text(path);
    return hirsel_core_exec_spawn(ctx,14,&prog,&args,&env,&label,&sub,
                                  mask & 1,(mask >> 1) & 1,mask >> 2,0);
}

static Process terminal(Word ctx, uint16_t cols, uint16_t rows) {
    Buffer prog = text("worker"), value = text("terminal"), args = {&value,1,1};
    Buffer pair[] = {text("INPUT"),text("granted")}, env = {pair,1,1};
    Buffer label = text("work"), sub = text("files");
    return hirsel_core_exec_spawn(ctx,14,&prog,&args,&env,&label,&sub,2,cols,rows,0);
}

static Outcome resize(Word ctx, Word proc, Word cols, Word rows) {
    return hirsel_core_host_io(ctx,75,proc,cols | rows << 16,1,0);
}

static Process launch(Word ctx, Word port, char *name, unsigned mask) {
    if (port == 14) return native(ctx,"worker",name,"INPUT","work","files",mask);
    Buffer prog = text(name), empty = {0};
    return hirsel_core_exec_spawn(ctx, port, &prog, &empty, &empty, &empty, &empty,
                                  mask & 1, (mask >> 1) & 1, mask >> 2, 0);
}

static Outcome recv_bytes(Word ctx, Word key, Buffer *buf, Word n) {
    return hirsel_core_host_recv_bounded(ctx, key, buf, n, 0, 0, 0, 0);
}

static Outcome send_bytes(Word ctx, Word key, Buffer *a, Buffer *b) {
    return hirsel_core_host_send_pair(ctx, key, a, b, 0, 0, 0, 0);
}

static Word word(Word ctx, Word call, Word i) {
    return ok(hirsel_core_call_word(ctx, call, i, 0));
}

static Word next(Word ctx, Word port, Word op, Word id) {
    Word call = ok(hirsel_core_port_next(ctx, port, 0));
    assert(call && word(ctx,call,0) == op && word(ctx,call,1) == id);
    return call;
}

static Word reply(Word ctx, Word port, Word call, Word tag, Word a) {
    return ok(hirsel_core_port_reply(ctx, port, call, tag, a, 0,0,0,0,0,0));
}

typedef struct { Word op, key; } Issue;

static uint8_t issue(Word ctx, Word *out, Word *arg) {
    (void)out;
    Issue *i = (Issue *)*arg;
    char data[4] = "abc";
    Buffer buf = {data,0,sizeof data}, bytes = {data,3,0}, none = {0};
    Outcome r = i->op == 0 ? launch(ctx,i->key,"echo",7).outcome
        : i->op == 1 ? recv_bytes(ctx,i->key,&buf,4) : send_bytes(ctx,i->key,&bytes,&none);
    if (r.status != 1) fprintf(stderr,"cancelled entry %lu: status %u error %lu\n",i->op,r.status,r.error);
    assert(r.status == 1 && !buf.len);
    return r.status;
}

static void cancelled_entry(Word ctx, Word op, Word key) {
    Issue i = {op,key};
    Word task = start(ctx,issue,(Word)&i), value;
    hirsel_core_cancel(ctx,task);
    Join j = hirsel_core_join(ctx,task,&value,0);
    assert(!j.status && j.kind == 2 && j.causes);
    hirsel_core_causes_drop(j.causes);
}

static Word clock_hand;
static uint8_t serve(Word ctx, Word *out, Word *in) {
    Word port = *in, call = next(ctx,port,0,4);
    for (Word i = 6; i <= 8; ++i) assert(word(ctx,call,i) == 1);
    ok(hirsel_core_port_reply(ctx, port, call, 17, 91,92,93,94,0,0,0));
    call = next(ctx,port,4,92);
    assert(word(ctx,call,2) == 3 && word(ctx,call,3) == 2);
    char b[8];
    Buffer buf = {b,0,sizeof b};
    for (Word i = 1; i <= 2; ++i) assert(!ok(hirsel_core_call_payload(ctx,call,i,&buf,0)));
    assert(buf.len == 5 && !memcmp(b,"abcde",5));
    reply(ctx,port,call,3,4);
    call = next(ctx,port,4,92);
    reply(ctx,port,call,16,5);
    call = next(ctx,port,5,92);
    assert(word(ctx,call,2) == 2);
    reply(ctx,port,call,0,0);
    call = next(ctx,port,3,93);
    assert(word(ctx,call,2) == 7 && word(ctx,call,3) == 4);
    assert(ok(hirsel_core_port_fill(ctx,port,call,&buf,0)) == 4);
    reply(ctx,port,call,3,4);
    call = next(ctx,port,3,94);
    assert(ok(hirsel_core_port_fill(ctx,port,call,&buf,0)) == 3);
    reply(ctx,port,call,16,5);
    call = next(ctx,port,3,94);
    assert(ok(hirsel_core_port_fill(ctx,port,call,&buf,0)) == 3);
    ok(hirsel_core_clock_advance_to(ctx,clock_hand,50,0));
    assert(hirsel_core_direct_yield(ctx));
    assert(reply(ctx,port,call,3,3) == 1);
    hirsel_core_drop_call(ctx,next(ctx,port,3,94));
    reply(ctx,port,next(ctx,port,3,93),3,0);
    call = next(ctx,port,1,91);
    ok(hirsel_core_clock_advance_to(ctx,clock_hand,100,0));
    assert(hirsel_core_direct_yield(ctx));
    assert(reply(ctx,port,call,18,23) == 1);
    reply(ctx,port,next(ctx,port,1,91),18,37);
    reply(ctx,port,next(ctx,port,2,91),0,0);
    for (Word i = 0; i < 3; ++i) {
        call = next(ctx,port,5,i == 2 ? 91 : 93+i);
        assert(word(ctx,call,2) == (i == 2 ? 0 : 1));
        reply(ctx,port,call,0,0);
    }
    *out = 1;
    return 0;
}

static uint8_t reject(Word ctx, Word *out, Word *in) {
    (void)out;
    Word call = next(ctx,*in,0,4);
    Outcome r = hirsel_core_port_reply(ctx,*in,call,17,1,2,3,4,0,0,0);
    assert(r.status == 1);
    return r.status;
}

static uint8_t withdrawn(Word ctx, Word *out, Word *in) {
    Buffer prog = text("echo"), empty = {0};
    Buffer pairs[] = {text("Z"),text("3"),text("AB"),text("2"),text("A"),text("1")};
    Buffer env = {pairs,3,3};
    Process p = hirsel_core_exec_spawn(ctx,*in,&prog,&empty,&env,&empty,&empty,1,1,1,0);
    assert(!p.outcome.status && !p.input && !p.output && !p.err);
    *out = p.outcome.error;
    return 0;
}

static uint8_t served(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    assert(launch(ctx,14,"echo",7).outcome.error == 1);
    Outcome clock = hirsel_core_provide_clock(ctx,1,0,0);
    clock_hand = clock.written;
    Outcome port = hirsel_core_provide_exec(ctx,136,0);
    Word task = start(ctx,withdrawn,ok(port));
    Word call = next(ctx,port.written,0,4);
    char keys[32];
    Buffer encoded = {keys,0,sizeof keys};
    assert(!ok(hirsel_core_call_payload(ctx,call,2,&encoded,0)));
    const char expected[] = "\1\0\0\0A\1\0\0\0""1\2\0\0\0AB\1\0\0\0""2\1\0\0\0Z\1\0\0\0""3";
    assert(encoded.len == sizeof expected - 1 && !memcmp(keys,expected,encoded.len));
    hirsel_core_cancel(ctx,task);
    assert(join(ctx,task,false) == 3);
    assert(ok(hirsel_core_port_reply(ctx,port.written,call,17,91,92,93,94,0,0,0)) == 1);
    task = start(ctx,serve,port.written);
    Process p = launch(ctx,ok(port),"echo",7);
    Word proc = ok(p.outcome);
    assert(proc && p.input && p.output && p.err && p.input != p.output && p.output != p.err);
    assert(hirsel_core_net_join(ctx,p.output,p.input,0).error);
    assert(hirsel_core_exec_signal(ctx,p.input,1,0).error);
    Buffer a = text("abc"), b = text("de");
    assert(ok(send_bytes(ctx,p.input,&a,&b)) == 4);
    assert(send_bytes(ctx,p.input,&a,&b).error == 5);
    hirsel_core_socket_drop(ctx,p.input);
    hirsel_core_socket_drop(ctx,p.input);
    assert(send_bytes(ctx,p.input,&a,&b).error == 1);
    char data[8] = {'x'};
    Buffer buf = {data,1,sizeof data};
    // The served port has no readiness call, so neither wait may send it a request.
    ok(hirsel_core_host_recv_ready(ctx,p.output,0,0,0,0));
    ok(hirsel_core_host_recv_ready(ctx,p.err,1,ok(clock),50,0));
    assert(hirsel_core_host_recv_ready(ctx,p.input,0,0,0,0).error == 1);
    assert(recv_bytes(ctx,p.output,&buf,0).error == 14);
    assert(ok(recv_bytes(ctx,p.output,&buf,4)) == 4);
    assert(recv_bytes(ctx,p.err,&buf,8).error == 5);
    assert(buf.len == 5 && !memcmp(data,"xabcd",5) && data[5] == 0);
    assert(hirsel_core_host_recv_bounded(ctx,p.err,&buf,8,1,ok(clock),50,0).error == 6);
    assert(buf.len == 5 && data[5] == 0);
    assert(recv_bytes(ctx,p.err,&buf,8).error == 5);
    for (int i = 0; i < 2; ++i) assert(!ok(recv_bytes(ctx,p.output,&buf,1)));
    assert(hirsel_core_exec_wait(ctx,proc,1,ok(clock),100,0).error == 2);
    assert(ok(hirsel_core_exec_wait(ctx,proc,1,clock.value,101,0)) == 37);
    assert(ok(hirsel_core_exec_wait(ctx,proc,0,0,0,0)) == 37);
    ok(hirsel_core_exec_signal(ctx,proc,1,0));
    hirsel_core_socket_drop(ctx,p.output);
    hirsel_core_socket_drop(ctx,p.err);
    hirsel_core_media_drop(ctx,proc);
    hirsel_core_media_drop(ctx,proc);
    assert(hirsel_core_exec_wait(ctx,proc,0,0,0,0).error == 1);
    assert(join(ctx,task,false) == 1);
    for (unsigned i = 0; i < 2; ++i) {
        port = hirsel_core_provide_exec(ctx,i ? 128 : 127,0);
        task = start(ctx,reject,port.written);
        assert(launch(ctx,ok(port),"echo",i ? 3 : 7).outcome.error == 4);
        join(ctx,task,true);
    }
    return 0;
}

extern const Word hirsel_core_os_exec_ops[3];
static pid_t descendant;
static Word binding[10];
static unsigned char encoded_binding[1 << 22];

static void load_binding(const char *file, const char *request) {
    FILE *f = fopen(file,"rb");
    assert(f);
    size_t n = fread(encoded_binding,1,sizeof encoded_binding,f);
    assert(n > 120 && feof(f) && !fclose(f));
    binding[0] = (Word)request;
    binding[1] = strlen((char *)binding[0]);
    binding[2] = (Word)(encoded_binding + 32);
    binding[3] = n - 32;
    memcpy(binding + 4, encoded_binding, 32);
}

static void no_children(void) {
    int status;
    assert(waitpid(-1,&status,WNOHANG) == -1 && errno == ECHILD);
}

static void refused(Process p, Word code) {
    assert(!p.outcome.status && p.outcome.error == (4 | (code << 32)));
    assert(!p.input && !p.output && !p.err);
}

static Word deadline(void) {
    struct timespec t;
    assert(!clock_gettime(CLOCK_MONOTONIC,&t));
    return t.tv_sec * 1000000000UL + t.tv_nsec;
}

static Word spent(void) {
    struct timespec t;
    assert(!clock_gettime(CLOCK_PROCESS_CPUTIME_ID,&t));
    return t.tv_sec * 1000000000UL + t.tv_nsec;
}

static uint8_t wait_task(Word ctx, Word *out, Word *arg) {
    Outcome r = hirsel_core_exec_wait(ctx,*arg,0,0,0,0);
    assert(!r.status);
    *out = r.error;
    return 0;
}

static uint8_t wait_exit_task(Word ctx, Word *out, Word *arg) {
    *out = ok(hirsel_core_exec_wait(ctx,*arg,0,0,0,0));
    return 0;
}

static uint8_t read_task(Word ctx, Word *out, Word *arg) {
    char data[1];
    Buffer buf = {data,0,1};
    Outcome r = recv_bytes(ctx,*arg,&buf,1);
    assert(!r.status && !buf.len);
    *out = r.error;
    return 0;
}

static uint8_t read_one_task(Word ctx, Word *out, Word *arg) {
    char data[1] = {0};
    Buffer buf = {data,0,1};
    Word n = ok(recv_bytes(ctx,*arg,&buf,1));
    assert(n == 1 && buf.len == 1);
    *out = (unsigned char)data[0];
    return 0;
}

static char payload[262145];
static uint8_t writer(Word ctx, Word *out, Word *arg) {
    Word pos = 0;
    while (pos < sizeof payload) {
        size_t first = pos == 0 ? 13 : 0;
        Buffer a = {payload+pos,first,0}, b = {payload+pos+first,sizeof payload-pos-first,0};
        Word n = ok(send_bytes(ctx,*arg,&a,&b));
        assert(n && n <= sizeof payload-pos);
        pos += n;
    }
    hirsel_core_socket_drop(ctx,*arg);
    *out = pos;
    return 0;
}

static uint8_t reader(Word ctx, Word *out, Word *arg) {
    char b[8192];
    Word pos = 0;
    for (;;) {
        Buffer buf = {b,0,sizeof b};
        Word n = ok(recv_bytes(ctx,*arg,&buf,6701));
        assert(n == buf.len && n <= 6701 && pos+n <= sizeof payload);
        if (!n) break;
        assert(!memcmp(payload+pos,b,n));
        pos += n;
    }
    hirsel_core_socket_drop(ctx,*arg);
    *out = pos;
    return 0;
}

static void shows(Word ctx, Word key, const char *expected) {
    char data[64];
    Buffer buf = {data,0,sizeof data};
    size_t n = strlen(expected);
    while (buf.len < n) {
        ok(hirsel_core_host_recv_ready(ctx,key,1,3,deadline()+5000000000UL,0));
        assert(ok(recv_bytes(ctx,key,&buf,n-buf.len)));
    }
    if (memcmp(data,expected,n)) fprintf(stderr,"terminal: %.*s\n",(int)n,data);
    assert(!memcmp(data,expected,n));
}

static void types(Word ctx, Word key, char *s) {
    Buffer line = text(s), none = {0};
    assert(ok(send_bytes(ctx,key,&line,&none)) == strlen(s));
}

static uint8_t terminals(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    const Word enotty = 4 | (Word)ENOTTY << 32;
    // EOF character, output after the leader's exit, and the end of output once no process
    // holds the terminal.
    Process p = terminal(ctx,300,70);
    Word proc = ok(p.outcome);
    assert(p.input && p.output && !p.err);
    shows(ctx,p.output,"300 70\r\n");
    ok(resize(ctx,proc,65535,1));
    shows(ctx,p.output,"65535 1\r\n");
    types(ctx,p.input,"hi\n");
    shows(ctx,p.output,"hi\r\nhi\r\n");
    cancelled_entry(ctx,1,p.output);
    assert(hirsel_core_host_recv_ready(ctx,p.output,1,3,deadline()+20000000,0).error == 6);
    ok(resize(ctx,proc,90,33));
    shows(ctx,p.output,"90 33\r\n");
    types(ctx,p.input,"\4");
    assert(ok(hirsel_core_exec_wait(ctx,proc,1,3,deadline()+5000000000UL,0)) == 17);
    shows(ctx,p.output,"L");
    assert(hirsel_core_host_recv_ready(ctx,p.output,1,3,deadline()+20000000,0).error == 6);
    hirsel_core_media_drop(ctx,proc);
    char ch;
    Buffer one = {&ch,0,1};
    for (int i = 0; i < 2; ++i) {
        ok(hirsel_core_host_recv_ready(ctx,p.output,1,3,deadline()+5000000000UL,0));
        assert(!ok(recv_bytes(ctx,p.output,&one,1)));
    }
    assert(resize(ctx,proc,80,24).error == 1);
    hirsel_core_socket_drop(ctx,p.input);
    hirsel_core_socket_drop(ctx,p.output);
    // Either half alone keeps the terminal open. The last one hangs the session up.
    for (int i = 0; i < 2; ++i) {
        p = terminal(ctx,80,24);
        proc = ok(p.outcome);
        shows(ctx,p.output,"80 24\r\n");
        hirsel_core_socket_drop(ctx,i ? p.output : p.input);
        ok(resize(ctx,proc,81,25));
        if (!i) shows(ctx,p.output,"81 25\r\n");
        assert(hirsel_core_exec_wait(ctx,proc,1,3,deadline()+20000000,0).error == 2);
        hirsel_core_socket_drop(ctx,i ? p.input : p.output);
        assert(resize(ctx,proc,82,26).error == enotty);
        assert(ok(hirsel_core_exec_wait(ctx,proc,1,3,deadline()+5000000000UL,0)) == (256 | SIGHUP));
        hirsel_core_media_drop(ctx,proc);
    }
    p = terminal(ctx,80,24);
    proc = ok(p.outcome);
    shows(ctx,p.output,"80 24\r\n");
    types(ctx,p.input,"\3");
    assert(ok(hirsel_core_exec_wait(ctx,proc,1,3,deadline()+5000000000UL,0)) == (256 | SIGINT));
    hirsel_core_media_drop(ctx,proc);
    // Teardown owns the halves and this whole child.
    ok(terminal(ctx,80,24).outcome);
    return 0;
}

static uint8_t sessions(Word ctx, Word cfg, Word out);

static void exits(Word ctx) {
    Process p = launch(ctx,14,"exit",0);
    Word proc = ok(p.outcome);
    assert(ok(hirsel_core_exec_wait(ctx,proc,0,0,0,0)) == 37);
    hirsel_core_media_drop(ctx,proc);
    no_children();
}

// The policy's digest binds every start. The digest of its source binds only a pinned policy.
static void changed_policy(Word ctx, bool pinned) {
    unsigned char *policy = (unsigned char *)(binding+4), *source = encoded_binding + 33;
    *policy ^= 1;
    assert(launch(ctx,14,"echo",7).outcome.error == 1);
    *policy ^= 1;
    *source ^= 1;
    if (pinned) assert(launch(ctx,14,"echo",7).outcome.error == 1);
    else exits(ctx);
    *source ^= 1;
}

static uint8_t pinned(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    changed_policy(ctx,true);
    exits(ctx);
    assert(!rename("exec-worker","exec-worker.real") && !symlink("exec-worker.real","exec-worker"));
    refused(launch(ctx,14,"echo",7),ELOOP);
    assert(!rename("exec-worker.real","exec-worker"));
    return 0;
}

static uint8_t live(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    assert(!prctl(PR_GET_DUMPABLE));
    Word request = binding[0], len = binding[1];
    binding[0] = (Word)"exec.hdata second";
    assert(launch(ctx,14,"echo",7).outcome.error == 1);
    binding[0] = (Word)"exec.hdata worker,second";
    binding[1] = strlen((char *)binding[0]);
    assert(launch(ctx,14,"echo",7).outcome.error == 1);
    binding[0] = request;
    binding[1] = len;
    assert(launch(ctx,14,"denied",7).outcome.error == 1);
    assert(native(ctx,"other","echo","INPUT","work","files",7).outcome.error == 1);
    assert(native(ctx,"worker","echo","LANG","work","files",7).outcome.error == 1);
    assert(native(ctx,"worker","echo","INPUT","root","files",7).outcome.error == 1);
    assert(native(ctx,"worker","echo","INPUT","work","../files",7).outcome.error == 1);
    assert(native(ctx,"worker","echo","INPUT","work","exec-link",7).outcome.error == 1);
    changed_policy(ctx,false);
    assert(!chmod("exec-worker",0755));
    exits(ctx);
    assert(!chmod("exec-worker",0444));
    refused(launch(ctx,14,"echo",7),EACCES);
    assert(!chmod("exec-worker",0555) && !rename("exec-worker","exec-worker.real"));
    refused(launch(ctx,14,"echo",7),ENOENT);
    assert(!symlink("exec-worker.real","exec-worker"));
    exits(ctx);
    assert(!rename("exec-worker.real","exec-worker"));
    assert(!rename("exec-helper","exec-helper.real"));
    refused(launch(ctx,14,"echo",7),ENOENT);
    assert(!rename("exec-helper.real","exec-helper"));
    assert(terminal(ctx,80,24).outcome.error == 1);
    cancelled_entry(ctx,0,14);
    no_children();
    return sessions(ctx,cfg,out);
}

static uint8_t sessions(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    Process p = launch(ctx,14,"echo",7);
    Word proc = ok(p.outcome);
    assert(resize(ctx,proc,80,24).error == (4 | (Word)ENOTTY << 32));
    cancelled_entry(ctx,1,p.output);
    cancelled_entry(ctx,2,p.input);
    assert(hirsel_core_exec_wait(ctx,proc,1,3,deadline()+1000000,0).error == 2);
    Word wait = start(ctx,wait_task,proc), read = start(ctx,read_task,p.output);
    assert(hirsel_core_direct_yield(ctx) && hirsel_core_direct_yield(ctx));
    // Neither the parked siblings nor this deadline may spin while the children are idle.
    Process quiet = launch(ctx,14,"echo",1);
    Word cpu = spent(), due = deadline()+300000000;
    assert(hirsel_core_exec_wait(ctx,ok(quiet.outcome),1,3,due,0).error == 2);
    assert(deadline() >= due && spent()-cpu < 100000000);
    hirsel_core_socket_drop(ctx,quiet.input);
    hirsel_core_media_drop(ctx,quiet.outcome.value);
    hirsel_core_cancel(ctx,wait);
    hirsel_core_cancel(ctx,read);
    assert(join(ctx,wait,false) == 3 && join(ctx,read,false) == 7);
    // Two fibers waiting on the same helper fd and two on the same pipe fd must park
    // without busy-spinning, then all wake cleanly once data arrives and the child exits.
    Process shared = launch(ctx,14,"echo",3);
    Word shared_proc = ok(shared.outcome);
    Word w1 = start(ctx,wait_exit_task,shared_proc), w2 = start(ctx,wait_exit_task,shared_proc);
    Word r1 = start(ctx,read_one_task,shared.output), r2 = start(ctx,read_one_task,shared.output);
    for (int i = 0; i < 4; ++i) assert(hirsel_core_direct_yield(ctx));
    cpu = spent();
    due = deadline()+300000000;
    assert(hirsel_core_exec_wait(ctx,shared_proc,1,3,due,0).error == 2);
    assert(deadline() >= due && spent()-cpu < 100000000);
    Buffer two = text("ab"), none = {0};
    assert(ok(send_bytes(ctx,shared.input,&two,&none)) == 2);
    hirsel_core_socket_drop(ctx,shared.input);
    Word c1 = join(ctx,r1,false), c2 = join(ctx,r2,false);
    assert((c1 == 'a' && c2 == 'b') || (c1 == 'b' && c2 == 'a'));
    assert(join(ctx,w1,false) == 17 && join(ctx,w2,false) == 17);
    hirsel_core_socket_drop(ctx,shared.output);
    hirsel_core_media_drop(ctx,shared_proc);
    Process late = launch(ctx,14,"echo",3);
    char echoed[4];
    Buffer kept = {echoed,0,sizeof echoed};
    ok(late.outcome);
    assert(hirsel_core_host_recv_ready(ctx,late.output,1,3,deadline()+20000000,0).error == 6);
    assert(ok(send_bytes(ctx,late.input,&two,&none)) == 2);
    for (int i = 0; i < 2; ++i) ok(hirsel_core_host_recv_ready(ctx,late.output,0,0,0,0));
    assert(ok(recv_bytes(ctx,late.output,&kept,4)) == 2 && !memcmp(echoed,"ab",2));
    hirsel_core_socket_drop(ctx,late.input);
    ok(hirsel_core_host_recv_ready(ctx,late.output,0,0,0,0));
    assert(!ok(recv_bytes(ctx,late.output,&kept,1)));
    hirsel_core_socket_drop(ctx,late.output);
    assert(ok(hirsel_core_exec_wait(ctx,late.outcome.value,0,0,0,0)) == 17);
    hirsel_core_media_drop(ctx,late.outcome.value);
    for (size_t i = 0; i < sizeof payload; ++i) payload[i] = (char)(i*71);
    Word w = start(ctx,writer,p.input), a = start(ctx,reader,p.output), b = start(ctx,reader,p.err);
    assert(join(ctx,w,false) == sizeof payload);
    assert(join(ctx,a,false) == sizeof payload);
    assert(join(ctx,b,false) == sizeof payload);
    assert(ok(hirsel_core_exec_wait(ctx,proc,1,3,deadline()+5000000000UL,0)) == 17);
    assert(ok(hirsel_core_exec_wait(ctx,proc,0,0,0,0)) == 17);
    hirsel_core_media_drop(ctx,proc);
    p = launch(ctx,14,"exit",1);
    proc = ok(p.outcome);
    assert(!p.output && !p.err && ok(hirsel_core_exec_wait(ctx,proc,0,0,0,0)) == 37);
    Buffer data = text("broken");
    assert(send_bytes(ctx,p.input,&data,&data).error == 5);
    hirsel_core_socket_drop(ctx,p.input);
    hirsel_core_media_drop(ctx,proc);
    // A checked-out session still needs a fresh grant check. A refusal must
    // retire its private stream without affecting the next pair of launches.
    assert(launch(ctx,14,"denied",7).outcome.error == 1);
    // Check an embedded NUL late in the caller's environment, both within
    // the borrowed request frame and beyond it. Each attempt follows a
    // complete launch so standalone runs have a session ready to reuse.
    for (unsigned i = 0; i < 2; ++i) {
        Word prior = ok(launch(ctx,14,"exit",0).outcome);
        assert(ok(hirsel_core_exec_wait(ctx,prior,0,0,0,0)) == 37);
        hirsel_core_media_drop(ctx,prior);
        char data[2048];
        size_t size = i ? sizeof data : 16;
        memset(data, 'a', size);
        data[size-1] = 0;
        Buffer prog = text("worker"), value = text("exit"), args = {&value,1,1};
        Buffer pair[] = {text("INPUT"),{data,size,size}}, env = {pair,1,1};
        Buffer label = text("work"), sub = text("files");
        Process bad = hirsel_core_exec_spawn(ctx,14,&prog,&args,&env,&label,&sub,0,0,0,0);
        assert(bad.outcome.error == 1 && !bad.input && !bad.output && !bad.err);
    }
    p = launch(ctx,14,"echo",3);
    Process other = launch(ctx,14,"echo",3);
    proc = ok(p.outcome);
    Word retained = ok(other.outcome);
    assert(proc != retained);
    ok(hirsel_core_exec_signal(ctx,proc,2,0));
    assert(ok(hirsel_core_exec_wait(ctx,proc,0,0,0,0)) == 265);
    hirsel_core_media_drop(ctx,proc);
    assert(hirsel_core_exec_signal(ctx,proc,1,0).error == 1);
    assert(hirsel_core_exec_wait(ctx,retained,1,3,deadline(),0).error == 2);
    hirsel_core_media_drop(ctx,retained);
    char ch;
    Buffer one = {&ch,0,1};
    assert(!ok(recv_bytes(ctx,other.output,&one,1)));
    hirsel_core_socket_drop(ctx,p.input);
    hirsel_core_socket_drop(ctx,p.output);
    hirsel_core_socket_drop(ctx,other.input);
    hirsel_core_socket_drop(ctx,other.output);
    p = launch(ctx,14,"group",2);
    proc = ok(p.outcome);
    assert(ok(hirsel_core_exec_wait(ctx,proc,0,0,0,0)) == 41);
    Buffer id = {&descendant,0,sizeof descendant};
    assert(ok(recv_bytes(ctx,p.output,&id,sizeof descendant)) == sizeof descendant);
    assert(descendant > 1);
    ok(hirsel_core_exec_signal(ctx,proc,1,0));
    assert(ok(recv_bytes(ctx,p.output,&one,1)) == 1 && ch == 'T');
    hirsel_core_media_drop(ctx,proc);
    one.len = 0;
    assert(!ok(recv_bytes(ctx,p.output,&one,1)));
    hirsel_core_socket_drop(ctx,p.output);
    // Run teardown also owns any handles still registered at the boundary.
    ok(launch(ctx,14,"echo",7).outcome);
    return 0;
}

static uint8_t installed(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    // An installed image is bound by the bytes in its record, not by its mode.
    struct stat image;
    assert(!chmod("../exec-worker",0755) && !stat("../exec-worker",&image));
    exits(ctx);
    int fd = open("../exec-worker",O_WRONLY|O_APPEND|O_CLOEXEC);
    assert(fd >= 0 && write(fd,"x",1) == 1 && !close(fd));
    refused(launch(ctx,14,"exit",0),EBADMSG);
    no_children();
    assert(!truncate("../exec-worker",image.st_size) && !chmod("../exec-worker",0555));
    Process p = launch(ctx,14,"exit",0);
    Word proc = ok(p.outcome);
    assert(!p.input && !p.output && !p.err);
    assert(ok(hirsel_core_exec_wait(ctx,proc,0,0,0,0)) == 37);
    hirsel_core_media_drop(ctx,proc);
    return 0;
}

static uint8_t retired(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    assert(launch(ctx,14,"exit",0).outcome.error == 1);
    return 0;
}

static Word embed_header;
static uint8_t embedded(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    unsigned char *size = encoded_binding + 32 + embed_header + 32;
    Word full = binding[3];
    uint32_t n, wrong;
    memcpy(&n,size,sizeof n);
    // Lengths that are empty, short, long, or beyond the blob.
    uint32_t lengths[] = {0,n-1,n+1,(uint32_t)full,UINT32_MAX};
    for (unsigned i = 0; i < sizeof lengths/sizeof *lengths; ++i) {
        wrong = lengths[i];
        memcpy(size,&wrong,sizeof wrong);
        assert(launch(ctx,14,"exit",0).outcome.error == 1);
    }
    memcpy(size,&n,sizeof n);
    // Cuts in the header, length, helper and policy.
    Word cuts[] = {embed_header,embed_header+34,embed_header+36,embed_header+36+n/2,embed_header+36+n,full-1};
    for (unsigned i = 0; i < sizeof cuts/sizeof *cuts; ++i) {
        binding[3] = cuts[i];
        assert(launch(ctx,14,"exit",0).outcome.error == 1);
    }
    binding[3] = full;
    no_children();
    // No usable TMPDIR: the helper must run from memory.
    assert(!setenv("TMPDIR","/nonexistent",1));
    exits(ctx);
    exits(ctx);
    unsigned char *magic = size + 4;
    *magic ^= 1;
    refused(launch(ctx,14,"exit",0),ENOEXEC);
    *magic ^= 1;
    no_children();
    return 0;
}

static uint8_t launched(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    exits(ctx);
    return 0;
}

#ifdef __x86_64__
#include "refuse.h"

static unsigned entries(const char *path) {
    DIR *d = opendir(path);
    assert(d);
    unsigned n = 0;
    for (struct dirent *e; (e = readdir(d));) n += e->d_name[0] != '.';
    closedir(d);
    return n;
}

static uint8_t staged(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    assert(!setenv("TMPDIR","/nonexistent",1));
    refused(launch(ctx,14,"exit",0),ENOENT);
    char dir[] = "/tmp/hirsel-exec-test.XXXXXX";
    assert(mkdtemp(dir) && !setenv("TMPDIR",dir,1));
    exits(ctx);
    assert(!entries(dir));
    unsigned char *magic = encoded_binding + 32 + embed_header + 36;
    *magic ^= 1;
    refused(launch(ctx,14,"exit",0),ENOEXEC);
    *magic ^= 1;
    assert(!entries(dir) && !rmdir(dir));
    no_children();
    return 0;
}

static uint8_t unexecuted(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    char dir[] = "/tmp/hirsel-exec-test.XXXXXX";
    assert(mkdtemp(dir) && !setenv("TMPDIR",dir,1));
    refused(launch(ctx,14,"exit",0),EACCES);
    assert(!entries(dir) && !rmdir(dir));
    no_children();
    return 0;
}

static void refuse_call(Word *input, unsigned call, unsigned code, Entry entry) {
    pid_t child = fork();
    assert(child >= 0);
    if (!child) {
        refuse(call,code);
        assert(!hirsel_core_os_run(input,0,entry));
        _exit(0);
    }
    int status;
    assert(waitpid(child,&status,0) == child && !status);
}
#endif

static uint8_t started(Word ctx, Word cfg, Word out) {
    (void)ctx; (void)cfg; (void)out;
    puts("started");
    return 0;
}

#ifdef __x86_64__
// EXEC-7 without close_range. UNAME26 makes the kernel report version 2.6.
static void unsupported(Word *input, unsigned long persona, const char *expected) {
    int text[2];
    assert(!pipe(text));
    pid_t child = fork();
    assert(child >= 0);
    if (!child) {
        assert(dup2(text[1],1) == 1 && dup2(text[1],2) == 2);
        assert(personality(persona) != -1);
        refuse(SYS_close_range,ENOSYS);
        uint8_t status = hirsel_core_os_run(input,0,started);
        fflush(stdout);
        _exit(status);
    }
    close(text[1]);
    char line[160];
    size_t got = 0;
    for (ssize_t rc; (rc = read(text[0],line+got,sizeof line-got)) > 0;) got += rc;
    int status;
    assert(waitpid(child,&status,0) == child && WIFEXITED(status) && WEXITSTATUS(status) == 103);
    assert(got == strlen(expected) && !memcmp(line,expected,got));
    close(text[0]);
}
#endif

// EXEC-7 with a real user namespace. User ID 0 holds no capability here, and the other user
// ID holds them all, so each case has one reason. The parent writes the map, because a host
// that restricts unprivileged user namespaces refuses the child's own write.
static void privileged(uint8_t (*run)(Word *, Word, Entry), Word *input, unsigned user) {
    int ready[2], go[2], text[2];
    assert(!pipe(ready) && !pipe(go) && !pipe(text));
    pid_t child = fork();
    assert(child >= 0);
    if (!child) {
        if (unshare(CLONE_NEWUSER)) _exit(errno == EINVAL || errno == EPERM ? 78 : EXIT_FAILURE);
        assert(write(ready[1],"",1) == 1);
        char mapped;
        assert(read(go[0],&mapped,1) == 1);
        struct __user_cap_header_struct header = {_LINUX_CAPABILITY_VERSION_3,0};
        struct __user_cap_data_struct caps[2] = {0};
        if (!user) assert(!syscall(SYS_capset,&header,caps));
        assert(!syscall(SYS_capget,&header,caps) && getuid() == user);
        if (user && !caps[0].permitted) _exit(77);
        assert(user || !caps[0].permitted);
        assert(dup2(text[1],1) == 1 && dup2(text[1],2) == 2);
        uint8_t status = run(input,0,started);
        fflush(stdout);
        _exit(status);
    }
    close(text[1]); close(ready[1]);
    char line[128];
    int status;
    if (read(ready[0],line,1) != 1) {
        assert(waitpid(child,&status,0) == child && WIFEXITED(status) && WEXITSTATUS(status) == 78);
        fputs("Skipped an Exec privilege refusal: this host cannot enter a user namespace\n",stderr);
        close(ready[0]); close(go[0]); close(go[1]); close(text[0]);
        return;
    }
    snprintf(line,sizeof line,"/proc/%d/uid_map",child);
    int map = open(line,O_WRONLY);
    int n = snprintf(line,sizeof line,"%u %u 1",user,getuid());
    assert(map >= 0 && write(map,line,n) == n && !close(map));
    assert(write(go[1],"",1) == 1);
    size_t got = 0;
    for (ssize_t rc; (rc = read(text[0],line+got,sizeof line-got)) > 0;) got += rc;
    assert(waitpid(child,&status,0) == child && WIFEXITED(status));
    if (user && WEXITSTATUS(status) == 77) {
        // AppArmor can report a new user namespace's capabilities as none.
        fputs("Skipped the Exec capability refusal: this host gives a user namespace no capability\n",stderr);
    } else {
        const char *expected = "Exec requires an unprivileged run\n";
        assert(WEXITSTATUS(status) == 103);
        assert(got == strlen(expected) && !memcmp(line,expected,got));
    }
    close(ready[0]); close(go[0]); close(go[1]); close(text[0]);
}

static unsigned fd_count(void) {
    DIR *d = opendir("/proc/self/fd");
    assert(d);
    unsigned n = 0;
    while (readdir(d)) ++n;
    closedir(d);
    return n;
}

int main(void) {
    alarm(30);
    if (missing_openat2()) {
        fputs("Direct Exec requires openat2. Under QEMU use the static emulator from the native toolchain.\n", stderr);
        return EXIT_FAILURE;
    }
    // The worker expects this soft limit, although the first startup raises it here.
    struct rlimit files;
    assert(!getrlimit(RLIMIT_NOFILE,&files) && files.rlim_max > 200);
    files.rlim_cur = 200;
    assert(!setrlimit(RLIMIT_NOFILE,&files));
    unsigned n = fd_count();
    Word input[40] = {1048576};
    assert(!hirsel_core_os_run(input,0,served));
    assert(!getrlimit(RLIMIT_NOFILE,&files) && files.rlim_cur == files.rlim_max);
    Word params[] = {13,0,2,0};
    assert(hirsel_core_os_exec_ops[0] == 0x31434558454c5248UL);
    load_binding("exec.binding","exec.hdata worker");
    input[5] = (1 << 13) | (1 << 2);
    input[7] = (Word)params;
    input[8] = 2;
    input[22] = (Word)binding;
    input[23] = 1;
    input[24] = (Word)hirsel_core_os_exec_ops;
    assert(prctl(PR_GET_DUMPABLE) == 1);
    uint8_t (*runs[])(Word *, Word, Entry) = {hirsel_core_os_run,hirsel_core_os_run_unthreaded};
    for (unsigned i = 0; i < 2; ++i) {
        privileged(runs[i],input,0);
        privileged(runs[i],input,1234);
    }
    memset(input+22,0,3*sizeof *input);
    assert(hirsel_core_os_run(input,0,live) == 103);
    input[22] = (Word)binding;
    input[23] = 1;
    input[24] = (Word)hirsel_core_os_exec_ops;
    input[5] &= ~(1UL << 13);
    assert(hirsel_core_os_run(input,0,live) == 103);
    input[5] |= 1UL << 13;
    // A native program (bit 52) or recipe (bit 54) whose image record is missing, or ends in the
    // middle of a line, does not start. Bit 55 leaves the record as the only reason: it skips the
    // comparison of a recipe's approval argument.
    static const unsigned char cut[] = "\1\0\0\0\1\0\0\0\17\0\0\0exec: x: image ";
    for (unsigned bit = 52; bit <= 54; bit += 2) {
        input[5] |= 1UL << bit | 1UL << 55;
        assert(hirsel_core_os_run(input,0,live) == 103);
        binding[8] = (Word)cut;
        binding[9] = sizeof cut - 1;
        assert(hirsel_core_os_run(input,0,live) == 103);
        binding[8] = binding[9] = 0;
        input[5] &= ~(1UL << bit | 1UL << 55);
    }
    assert(!hirsel_core_os_run(input,0,live));
    no_children();
    {
        pid_t pid = fork();
        assert(pid >= 0);
        if (!pid) {
            assert(signal(SIGINT, SIG_IGN) != SIG_ERR && signal(SIGPIPE, SIG_IGN) != SIG_ERR);
            _exit(hirsel_core_os_run(input, 0, launched));
        }
        int status;
        assert(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && !WEXITSTATUS(status));
    }
#ifdef __x86_64__
    refuse_call(input,SYS_clone3,ENOSYS,launched);
    unsupported(input,UNAME26,"Exec requires clone with CLONE_PIDFD and close_range (Linux 5.9 or later)\n");
    unsupported(input,0,"Exec requires clone with CLONE_PIDFD and close_range, and one is blocked here, "
                        "for example by a container\n");
#endif
    assert(kill(descendant,0) == -1 && errno == ESRCH);
    load_binding("pinned.binding","pinned.hdata worker");
    assert(!hirsel_core_os_run(input,0,pinned));
    no_children();
    load_binding("terminal.binding","terminal.hdata worker");
    assert(!hirsel_core_os_run(input,0,terminals));
    no_children();
    load_binding("installed.binding","installed.hdata worker");
    assert(!chdir("files"));
    assert(!hirsel_core_os_run(input,0,installed));
    no_children();
    assert(!chdir(".."));
    // The retired v4 record: first only its domain differs, then it carries limits.
    for (unsigned i = 0; i < 2; ++i) {
        load_binding(i ? "exec-limits.binding" : "exec-v4.binding","exec.hdata worker");
        assert(!hirsel_core_os_run(input,0,retired));
        no_children();
    }
    assert(!rename("exec-helper","exec-helper.real"));
    struct { char *file, *request, *header; } forms[] = {
        {"exec-embed.binding","exec.hdata worker","embed:"},
        {"installed-embed.binding","installed.hdata worker","install-embed:"},
    };
    for (unsigned i = 0; i < 2; ++i) {
        load_binding(forms[i].file,forms[i].request);
        embed_header = strlen(forms[i].header) + 1;
        assert(!encoded_binding[32] && !memcmp(encoded_binding+33,forms[i].header,embed_header-1));
        assert(!hirsel_core_os_run(input,0,embedded));
        no_children();
        pid_t standalone = fork();
        assert(standalone >= 0);
        if (!standalone) {
            input[5] |= 1UL << 58;
            assert(signal(SIGPIPE,SIG_IGN) != SIG_ERR && signal(SIGINT,SIG_IGN) != SIG_ERR);
            assert(!hirsel_core_os_run(input,0,sessions));
            no_children();
            assert(kill(descendant,0) == -1 && errno == ESRCH);
            assert(n == fd_count());
            _exit(0);
        }
        int status;
        assert(waitpid(standalone,&status,0) == standalone && WIFEXITED(status) && !WEXITSTATUS(status));
#ifdef __x86_64__
        refuse_call(input,SYS_memfd_create,ENOSYS,staged);
        refuse_call(input,SYS_memfd_create,EACCES,staged);
        refuse_call(input,SYS_memfd_create,EPERM,staged);
        refuse_call(input,SYS_execveat,EACCES,unexecuted);
#endif
    }
    assert(!rename("exec-helper.real","exec-helper"));
    assert(n == fd_count());
    puts("Exec served and helper pipes, transfer, EOF, reset, timed waits, cancellation, custody, terminals and embedded helpers passed");
}
