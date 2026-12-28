// The op 254 records of README.md.
#pragma once
#include "tls_api.h"
#include <elf.h>
#include <fcntl.h>
#include <sys/mman.h>
#include <sys/stat.h>

typedef struct { uint8_t *data; Word len, cap; } View;
typedef uint8_t (*Kernel)(const View *);
typedef struct { uint8_t layout[32]; Word len; const char *role; uint32_t role_len, issuer, mode, zero; } Input;
typedef struct { uint8_t layout[32]; Word at, len; const char *rights; uint32_t rights_len, zero; Word parents; } Output;
typedef struct {
    uint32_t version, record, inputs, outputs, updated, depth;
    Word witness, scratch, disclosed, stage, steps, per, block;
    uint8_t contract[32], implementation[32];
    Kernel entry;
    const Input *input;
    const Output *output;
    const Word *variants;
    Word variant_count;
} Row;
typedef struct { Word count; const Row *rows; } Table;
typedef struct { const void *a; Word a_len; const void *b; Word b_len, n; const char *uses; Word uses_len, random; } Operands;
_Static_assert(sizeof(Row) == 184 && sizeof(Input) == 64 && sizeof(Output) == 72 && sizeof(Operands) == 64, "layout");

#define ANY UINT64_MAX
#define NONE UINT32_MAX
// More stack than a kernel in C takes here.
#define ROOMY 4096
#define ACCESS "d0ccaa295eb6e351ac0401d5cab7d727883e7c69d9bee2e264e603f5ac130568"
#define REFRESH "eca2d4acad9a94bf205d4f7c7985011e03e93856148511781bc53980b7264587"
#define SOURCE "2b39f857cb970253a5f08d0a2ff39d4d2af664944dfa5f94adaea681f3584fd8"

static void hex(uint8_t *out, const char *text) {
    for (int i = 0; i < 32; i++) assert(sscanf(text + 2 * i, "%2hhx", out + i) == 1);
}

// The kernel that a compiled program carries for a contract, mapped from the program's file.
// A kernel is position independent and reaches only the segment that holds it.
__attribute__((unused)) static Kernel shipped(const char *program, const char *contract, uint32_t *depth) {
    uint8_t want[32];
    struct stat file;
    int fd = open(program, O_RDONLY);
    assert(fd >= 0 && !fstat(fd, &file));
    const uint8_t *image = mmap(0, file.st_size, PROT_READ, MAP_PRIVATE, fd, 0);
    assert(image != MAP_FAILED);
    hex(want, contract);
    const Row *row = 0;
    for (Word at = 0; at + sizeof(Row) <= (Word)file.st_size; at += 8) {
        const Row *r = (const Row *)(image + at);
        if (memcmp(r->contract, want, 32) || r->version != 2 || r->inputs != 2) continue;
        assert(!row && !r->outputs && r->disclosed == 1 && r->stage == 1);
        row = r;
    }
    assert(row && row->depth);
    *depth = row->depth;
    const Elf64_Ehdr *head = (const Elf64_Ehdr *)image;
    const Elf64_Phdr *part = (const Elf64_Phdr *)(image + head->e_phoff);
    for (int i = 0; i < head->e_phnum; i++) {
        Word at = (Word)row->entry - part[i].p_vaddr;
        if (part[i].p_type != PT_LOAD || !(part[i].p_flags & PF_X) || at >= part[i].p_filesz) continue;
        uint8_t *code = mmap(0, part[i].p_filesz, PROT_READ | PROT_EXEC, MAP_PRIVATE, fd, part[i].p_offset);
        assert(code != MAP_FAILED);
        return (Kernel)(code + at);
    }
    assert(!"the kernel is in no executable segment");
}
