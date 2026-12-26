// Recover the Direct payload from a trusted staged CLI. Only the two
// appended segments and the compiler identity enter the binder input.
#define _GNU_SOURCE
#include <assert.h>
#include <elf.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static unsigned char *read_file(const char *name, size_t *len) {
    FILE *f = fopen(name, "rb");
    assert(f && !fseek(f, 0, SEEK_END));
    *len = ftell(f);
    unsigned char *p = malloc(*len);
    rewind(f);
    assert(p && fread(p, 1, *len, f) == *len);
    fclose(f);
    return p;
}

static void emit(const void *p, size_t n) {
    assert(fwrite(p, 1, n, stdout) == n);
}

int main(int argc, char **argv) {
    assert(argc == 3);
    size_t n, size;
    unsigned char *stage = read_file(argv[1], &n), *shell = read_file(argv[2], &size);
    Elf64_Ehdr *e = (void *)stage;
    assert(e->e_machine == EM_X86_64 && e->e_phnum >= 7);
    Elf64_Phdr *ph = (void *)(stage + e->e_phoff);
    Elf64_Phdr text = {0}, pool = {0}, data = {0};
    for (size_t i = 0; i < e->e_phnum; ++i) {
        if (ph[i].p_type != PT_LOAD) continue;
        if (ph[i].p_flags == (PF_R | PF_X)) text = ph[i];
        if (ph[i].p_flags == PF_R) pool = ph[i];
    }
    assert(text.p_flags == (PF_R | PF_X) && pool.p_flags == PF_R);
    assert(text.p_offset + text.p_filesz <= pool.p_offset && pool.p_offset + pool.p_filesz == n);
    uint64_t *abi = memmem(stage, text.p_offset, "HIRSEL_LSH_ABI03", 16);
    assert(abi && abi[2] == 1 && abi[3] == 37);
    for (size_t i = 0; i < e->e_phnum; ++i)
        if (ph[i].p_type == PT_LOAD && abi[6] >= ph[i].p_vaddr &&
            abi[6] + 32 <= ph[i].p_vaddr + ph[i].p_filesz)
            data = ph[i];
    assert(data.p_flags == (PF_R | PF_W));
    unsigned char *code = stage + text.p_offset;
    uint64_t first = 0;
    for (size_t i = 64; i + 37 * 64 < text.p_filesz; i += 64) {
        size_t j = 0;
        for (; j < 37; j++) {
            size_t off = i + 64 * j;
            int32_t rel;
            memcpy(&rel, code + off + 1, 4);
            if (code[off] != 0xe9 || text.p_vaddr + off + 5 + rel != abi[7 + j]) break;
            for (int k = 5; k < 64; ++k) assert(code[off + k] == 0xcc);
        }
        if (j == 37) {
            assert(!first);
            first = i;
        }
    }
    assert(first);
    for (size_t i = 0; i < 37; ++i) {
        unsigned char *slot = code + first + i * 64;
        slot[0] = 15;
        slot[1] = 11;
        memset(slot + 2, 0xcc, 62);
    }
    uint64_t header[] = {first, first + 37 * 64, text.p_filesz};
    emit(&size, 8);
    emit(stage + data.p_offset + abi[6] - data.p_vaddr, 32);
    emit(shell, size);
    emit(header, sizeof header);
    emit(code, text.p_filesz);
    emit(stage + pool.p_offset, pool.p_filesz);
    free(shell);
    free(stage);
}
