// The op 254 records of PROTECTED.md.
#pragma once
#include "tls_api.h"
#include <elf.h>
#include <fcntl.h>
#include <sys/mman.h>
#include <sys/stat.h>

typedef struct { uint8_t *data; Word len, cap; } View;
typedef uint8_t (*Kernel)(const View *);
typedef struct { uint8_t layout[32]; Word len, zero[3]; } Input;
typedef struct { uint8_t layout[32]; Word at, len, zero[2], parents; } Output;
typedef struct {
    uint32_t version, record, inputs, outputs, updated, depth;
    Word witness, scratch, disclosed, stage, steps, per, block;
    const char *name;
    Word name_len, zero[2];
    uint8_t implementation[32];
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

// The code that a compiled program carries for a secret fn of two inputs and one disclosed byte,
// mapped from the program's file. It is position independent and reaches only the segment that
// holds it. The rows, their count and their first address come before the table's mark, and the
// names after it.
__attribute__((unused)) static Kernel shipped(const char *program, const char *name, uint32_t *depth) {
    struct stat file;
    int fd = open(program, O_RDONLY);
    assert(fd >= 0 && !fstat(fd, &file));
    const uint8_t *image = mmap(0, file.st_size, PROT_READ, MAP_PRIVATE, fd, 0);
    assert(image != MAP_FAILED);
    const uint8_t *mark = image, *end = image + file.st_size - 16;
    while (mark < end && memcmp(mark, "secret fn table3", 16)) mark += 8;
    assert(mark < end);
    Word count, first;
    memcpy(&count, mark - 16, 8);
    memcpy(&first, mark - 8, 8);
    const Row *rows = (const Row *)(mark - 16) - count, *row = 0;
    for (Word i = 0; i < count; i++) {
        const char *text = (const char *)rows + ((Word)rows[i].name - first);
        if (rows[i].name_len == strlen(name) && !memcmp(text, name, strlen(name))) row = &rows[i];
    }
    assert(row && row->version == 3 && row->depth);
    assert(row->inputs == 2 && !row->outputs && row->disclosed == 1 && row->stage == 1);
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
