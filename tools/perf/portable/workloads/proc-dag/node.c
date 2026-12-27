#include <stdint.h>
#include <unistd.h>

int main(void) {
    uint8_t input[2];
    if (read(0, input, 2) != 2) return 100;
    uint8_t step = input[1];
    uint8_t next = input[0] * 33 + step + 1;
    uint8_t diagnostic = input[0] ^ step;
    if (write(1, &next, 1) != 1 || write(2, &diagnostic, 1) != 1) return 101;
    if (step == 63) {
        alarm(10);
        for (;;) pause();
    }
    return step % 13 == 12 ? 7 : 0;
}
