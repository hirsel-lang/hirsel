#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <sys/socket.h>
#include <unistd.h>

#ifdef NDEBUG
#error assertions required
#endif

extern int hirsel_kernel_issuer_pair(int out[2]);
extern int hirsel_kernel_place_pair(int out[2]);
extern int hirsel_kernel_issuer_send_lifecycle(int, unsigned char, int);
extern int hirsel_kernel_place_receive_lifecycle(int, unsigned char *, int *);
extern int hirsel_kernel_issuer_send_front(int, unsigned char, int);
extern int hirsel_kernel_place_receive_front(int, unsigned char *, int *);
extern int hirsel_kernel_place_send(int, unsigned char, int);
extern int hirsel_kernel_issuer_receive(int, unsigned char *, int *);
extern int hirsel_kernel_issuer_shutdown(int);
extern int hirsel_kernel_place_shutdown(int);

static void empty(int fd) {
    char byte;
    assert(recv(fd, &byte, 1, MSG_DONTWAIT) == -1 && errno == EAGAIN);
}

static void transfer(int from, int to, int tag,
                     int (*send_right)(int, unsigned char, int),
                     int (*receive_right)(int, unsigned char *, int *)) {
    int pair[2], received = -1;
    unsigned char service = 255;
    assert(hirsel_kernel_place_pair(pair) == 0);
    assert(send_right(from, tag, pair[1]) == 0);
    assert(receive_right(to, &service, &received) == 0);
    assert(service == tag && received != pair[1] && fcntl(received, F_GETFD) == FD_CLOEXEC);
    assert(close(pair[1]) == 0);
    assert(write(received, "!", 1) == 1 && close(received) == 0);
    char byte;
    assert(read(pair[0], &byte, 1) == 1 && byte == '!');
    assert(recv(pair[0], &byte, 1, MSG_DONTWAIT) == 0);
    assert(close(pair[0]) == 0);
}

int main(void) {
    int channel[2], life[2], child = -1;
    assert(hirsel_kernel_issuer_pair(channel) == 0);
    assert(socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, life) == 0);
    for (int tag = 0; tag < 256; ++tag) {
        if (tag != 0) assert(hirsel_kernel_issuer_send_lifecycle(channel[0], tag, life[1]) == EPROTO);
        if (tag != 1 && tag != 2) assert(hirsel_kernel_place_send(channel[1], tag, life[1]) == EPROTO);
        if (tag != 3) assert(hirsel_kernel_issuer_send_front(life[0], tag, channel[0]) == EPROTO);
        empty(channel[0]);
        empty(channel[1]);
        empty(life[1]);
    }
    unsigned char service = 255;
    assert(hirsel_kernel_issuer_send_lifecycle(channel[0], 0, life[1]) == 0);
    assert(hirsel_kernel_place_receive_lifecycle(channel[1], &service, &child) == 0);
    assert(service == 0 && child != life[1] && fcntl(child, F_GETFD) == FD_CLOEXEC);
    assert(close(life[1]) == 0);
    transfer(life[0], child, 3, hirsel_kernel_issuer_send_front, hirsel_kernel_place_receive_front);
    for (int tag = 1; tag <= 2; ++tag)
        transfer(channel[1], channel[0], tag, hirsel_kernel_place_send, hirsel_kernel_issuer_receive);
    assert(close(life[0]) == 0);
    int pending = -1;
    service = 255;
    assert(hirsel_kernel_place_receive_front(child, &service, &pending) == EIO);
    assert(pending == -1 && service == 255);
    assert(close(child) == 0);
    assert(hirsel_kernel_issuer_shutdown(channel[0]) == 0);
    assert(hirsel_kernel_place_receive_lifecycle(channel[1], &service, &pending) == EIO);
    assert(pending == -1 && service == 255);
    assert(hirsel_kernel_place_shutdown(channel[1]) == 0);
    assert(close(channel[0]) == 0 && close(channel[1]) == 0);
}
