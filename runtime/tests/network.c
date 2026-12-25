#define _GNU_SOURCE
#include "hirsel_rt.h"
#include <assert.h>
#include <arpa/inet.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
#include "openat2.h"

typedef uint64_t word;
typedef uint8_t byte;
#define VIEW(s) (hirsel_buffer){(byte *)(s),sizeof(s)-1,0}
#define UNIX(d,s) {.dir=4,.family=d,.hi=1,.patterns=(byte *)"r" s,.patterns_len=sizeof(s)}
#define LOOP 0x7f000001
static unsigned runs, no_beneath;
static int receiver;
static uint16_t port;
// The size the host set on the UDP socket bound to a loopback port.
static int receive_size(uint16_t bound) {
    for (int fd = 3; fd < 256; fd++) {
        struct sockaddr_in at;
        socklen_t len = sizeof at;
        int type = 0, size = 0;
        socklen_t n = sizeof type;
        if (getsockname(fd,(void *)&at,&len) || at.sin_family != AF_INET || ntohs(at.sin_port) != bound) continue;
        if (getsockopt(fd,SOL_SOCKET,SO_TYPE,&type,&n) || type != SOCK_DGRAM) continue;
        n = sizeof size;
        assert(!getsockopt(fd,SOL_SOCKET,SO_RCVBUF,&size,&n));
        return size;
    }
    return 0;
}

static void udp_packet(byte *row, word pos, word n, uint8_t last_octet, uint16_t dst_port) {
    memset(row, 0, 48);
    memcpy(row + 8, &pos, 8);
    memcpy(row + 16, &n, 8);
    row[26] = 127;
    row[29] = last_octet;
    memcpy(row + 42, &dst_port, 2);
}

static void check_udp_batch(void *ctx, word socket) {
    hirsel_buffer payload = VIEW("alpha-beta--gamma");
    byte rows[4 * 48];
    udp_packet(rows + 0 * 48, 0, 5, 1, port);
    udp_packet(rows + 1 * 48, 6, 4, 1, port);
    udp_packet(rows + 2 * 48, 10, 0, 1, port);
    udp_packet(rows + 3 * 48, 12, 5, 1, port);
    hirsel_buffer batch = {rows, 4, 0};
    hirsel_outcome sent = hirsel_core_host_udp_send(ctx, socket, &payload, &batch, 0, 0, 0, 1);
    assert(!sent.error && sent.value == 4 && sent.written == 4);
    const char *want[] = {"alpha", "beta", "", "gamma"};
    const ssize_t want_len[] = {5, 4, 0, 5};
    char buf[16];
    for (int i = 0; i < 4; i++) {
        ssize_t got = recv(receiver, buf, sizeof buf, MSG_DONTWAIT);
        assert(got == want_len[i] && (!got || !memcmp(buf, want[i], (size_t)got)));
    }
    assert(recv(receiver, buf, sizeof buf, MSG_DONTWAIT) < 0);
    udp_packet(rows + 1 * 48, 15, 4, 1, port);
    assert(hirsel_core_host_udp_send(ctx, socket, &payload, &batch, 0, 0, 0, 1).error == 2);
    assert(recv(receiver, buf, sizeof buf, MSG_DONTWAIT) < 0);
}

static byte root(void *ctx, word *cfg, byte *out) {
    (void)out;
    runs++;
    word net = *(word *)cfg[3];
#define PERMIT(f,h,l,p) hirsel_core_net_permits_connect(ctx,net,f,h,l,p,1).value
    assert(PERMIT(0,0,0x08080808,443) && !PERMIT(0,0,0x0a000001,443));
    assert(!PERMIT(0,0,0xa9fea9fe,443) && !PERMIT(0,0,0xc0000201,443));
    assert(PERMIT(1,0x2606470047000000,0x1111,443));
    assert(!PERMIT(1,0x0064ff9b00000000,0x7f000001,443));
    assert(!PERMIT(1,0x20020a0000010000,0,443));
    assert(!PERMIT(1,0x2001000008080808,0x80fffffe,443));
    assert(!PERMIT(1,0x3fff000000000000,1,443));
    assert(!PERMIT(0,0,LOOP,0) && !PERMIT(0,0,0x80000001,1234));
    assert(PERMIT(0,0,0xc00002ff,8000) && PERMIT(0,0,0xc0000200,8099));
    assert(!PERMIT(0,0,0xc0000300,8001) && !PERMIT(0,0,0xc0000201,8100));
    assert(PERMIT(1,0x20010db800000001,0x1234fffffffffffe,443));
    assert(!PERMIT(1,0x20010db800000001,0x1235000000000000,443));
    assert(!PERMIT(1,0,0xffff7f000001,443) && !PERMIT(1,0xfe80000000000000,1,443));
    assert(hirsel_core_host_listen(ctx,net,0,0,0xc0000201,8001,8,1).error == 2);
    assert(hirsel_core_host_listen(ctx,net,1,0,2,0,8,1).error == 2);
    for (byte family=0;family<2;family++) {
        word lo = family ? 1 : LOOP;
        hirsel_address_outcome a = hirsel_core_host_listen(ctx,net,family,0,lo,0,8,1);
        assert(a.port && !a.error && a.family == family && a.lo == lo);
        assert(hirsel_core_host_connect(ctx,net,family,0,lo,a.port,0,0,0,1).value);
        assert(hirsel_core_host_connect(ctx,net,family,0,lo+1,a.port,0,0,0,1).error == 2);
        word stream[14] = {family,0,lo,0,8,1};
        assert(hirsel_core_host_io(ctx,245,net,(hirsel_buffer *)stream,0,1).value && stream[3]);
        stream[3] = 0;
        assert(hirsel_core_host_io(ctx,246,net,(hirsel_buffer *)stream,8,1).value && stream[3]);
        stream[4] = 0;
        assert(hirsel_core_host_io(ctx,246,net,(hirsel_buffer *)stream,7,1).value);
        stream[2]++;
        assert(hirsel_core_host_io(ctx,246,net,(hirsel_buffer *)stream,7,1).error == 2);
    }
    word options[4] = {64 | (1536UL << 32)};
    assert(hirsel_core_host_udp_bind(ctx,net,1,0,1,0,options,1).error == 2);
    options[0]++;
    assert(hirsel_core_host_udp_open(ctx,net,false,options,1).error == 0x1600000008);
    options[0]--;
    options[2] = 50;
    assert(hirsel_core_host_udp_open(ctx,net,false,options,1).error == 0x4000000200000008);
    options[2] = 0;
    options[1] = 4096;
    hirsel_address_outcome sized = hirsel_core_host_udp_bind(ctx,net,0,0,LOOP,0,options,1);
    assert(sized.value && !sized.error);
    int small = receive_size(sized.port);
#ifdef __linux__
    assert(small == 8192);
#else
    assert(small == 4096);
#endif
    hirsel_core_socket_drop(ctx,sized.value);
    options[1] = 0;
    hirsel_address_outcome udp = hirsel_core_host_udp_bind(ctx,net,0,0,LOOP,0,options,1);
    assert(udp.value && udp.port >= 42000 && udp.port <= 42127);
    byte tx[96] = {0};
    tx[16] = 4;
    tx[26] = 127;
    tx[29] = 1;
    memcpy(tx+42,&port,2);
    memcpy(tx+48,tx,48);
    tx[48+29] = 2;
    hirsel_buffer bytes=VIEW("sent"), packets={tx,2,0};
#define SEND() hirsel_core_host_udp_send(ctx,udp.value,&bytes,&packets,0,0,0,1)
    assert(SEND().error == 2);
    char received[4];
    assert(recv(receiver,received,4,MSG_DONTWAIT) < 0);
    packets.len=1;
    assert(SEND().value == 1 && recv(receiver,received,4,MSG_DONTWAIT) == 4 && !memcmp(received,"sent",4));
    check_udp_batch(ctx, udp.value);
    hirsel_core_socket_drop(ctx,udp.value);
    assert(SEND().error == 2);
    udp.value = hirsel_core_host_udp_open(ctx,net,false,options,1).value;
    assert(udp.value && SEND().value == 1 && recv(receiver,received,4,MSG_DONTWAIT) == 4);
    check_udp_batch(ctx, udp.value);
    hirsel_buffer label=VIEW("r"), path=VIEW("socket"), escape=VIEW("../socket"), other=VIEW("other");
    assert(hirsel_core_host_listen_unix(ctx,net,&label,&escape,8,0).error == 2);
    assert(hirsel_core_host_listen_unix(ctx,net,&label,&other,8,0).error == 2);
    assert(hirsel_core_host_listen_unix(ctx,net,&other,&path,8,0).error == 2);
    assert(hirsel_core_host_bind_datagram(ctx,net,&label,&path,0).error == 2);
    assert(hirsel_core_host_listen_unix(ctx,net,&label,&path,8,0).value);
    hirsel_outcome client=hirsel_core_host_connect_unix(ctx,net,&label,&path,0,0,0,0);
    assert(no_beneath ? client.error != 0 : client.value != 0);
    path=VIEW("datagram");
    word rx=hirsel_core_host_bind_datagram(ctx,net,&label,&path,0).value;
    word tx_socket=hirsel_core_host_open_datagram(ctx,net,0).value;
    assert(rx && tx_socket && hirsel_core_host_connect_datagram(ctx,net,&label,&path,0).error);
    assert(hirsel_core_host_send_to(ctx,tx_socket,&label,&other,&bytes,0,0,0,0).error == 2);
    assert(hirsel_core_host_send_datagram(ctx,tx_socket,&bytes,0,0,0,0).error == 2);
    client=hirsel_core_host_connect_datagram(ctx,tx_socket,&label,&path,0);
    assert(no_beneath ? client.error != 0 : !client.error);
    if (!no_beneath) {
        hirsel_buffer reply={(byte *)received,0,3};
        assert(!hirsel_core_host_send_datagram(ctx,tx_socket,&bytes,0,0,0,0).error);
        hirsel_outcome got=hirsel_core_host_recv_datagram(ctx,rx,&reply,0,0,0,0);
        assert(got.value == 4 && got.written == 1 && reply.len == 3 && !memcmp(received,"sen",3));
        assert(!hirsel_core_host_send_to(ctx,tx_socket,&label,&path,&bytes,0,0,0,0).error);
        got=hirsel_core_host_recv_datagram(ctx,rx,&reply,0,0,0,0);
        assert(got.value == 4 && got.written == 1 && reply.len == 3);
    }
    path=VIEW("xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx");
    assert(hirsel_core_host_listen_unix(ctx,net,&label,&path,8,0).error == ((36UL << 32) | 5));
    return 0;
}

int main(void) {
    no_beneath = missing_openat2();
    assert(!mkdir("scope",0700) && !chdir("scope"));
    receiver=socket(AF_INET,SOCK_DGRAM,0);
    struct sockaddr_in local={.sin_family=AF_INET,.sin_addr.s_addr=htonl(LOOP)};
    socklen_t len=sizeof local;
    assert(receiver>=0 && !bind(receiver,(void *)&local,len) && !getsockname(receiver,(void *)&local,&len));
    port=ntohs(local.sin_port);
    hirsel_net_rule rules[]={
        {.dir=0,.lo=0xc0000200,.bits=24,.first=8000,.last=8099},
        {.dir=0,.family=1,.hi=0x20010db800000001,.lo=0x1234000000000000,.bits=80,.first=443,.last=443},
        {.dir=1,.lo=0x7f000000,.bits=8,.last=65535},
        {.dir=1,.family=1,.lo=1,.bits=128,.last=65535},
        {.dir=0,.lo=LOOP,.bits=32,.first=1,.last=65535},
        {.dir=0,.family=1,.lo=1,.bits=128,.first=1,.last=65535},
        {.dir=6,.lo=LOOP,.bits=32,.first=42000,.last=42127},
        {.dir=7,.lo=LOOP,.bits=32,.first=port,.last=port},
        {.dir=0,.reach=1,.first=443,.last=443},
        {.dir=0,.reach=1,.family=1,.first=443,.last=443},
        UNIX(1,"socket"),UNIX(0,"socket"),UNIX(2,"datagram"),UNIX(3,"datagram"),
        UNIX(1,"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"),
        {.dir=5,.hi=1,.patterns=(byte *)"r.",.patterns_len=2}
    };
    hirsel_requirement grant = {1,0};
    hirsel_os_config config={.root_limit=1048576,.grant_mask=2,.parameters=&grant,
        .parameters_len=1,.net_rules=rules,.net_rules_len=sizeof rules/sizeof rules[0]};
#define RUN() hirsel_core_os_run(&config,NULL,root)
    config.net_rules_len--;
    assert(RUN()==103 && !runs);
    config.net_rules_len++;
    rules[1].lo++;
    assert(RUN()==103 && !runs);
    rules[1].lo--;
    rules[8].lo=0x0a000000;
    rules[8].bits=8;
    assert(RUN()==103 && !runs);
    rules[8].lo=rules[8].bits=0;
    rules[6].reach=1;
    assert(RUN()==103 && !runs);
    rules[6].reach=0;
    rules[7].dir=255;
    assert(RUN()==103 && !runs);
    rules[7].dir=7;
    assert(!RUN() && runs==1 && !close(receiver));
    puts("16 rows, Public reach, IPv4/IPv6 listen/connect, /8 /24 /80 CIDR and ports, UDP batch denial before send, Unix root and direction passed");
}
