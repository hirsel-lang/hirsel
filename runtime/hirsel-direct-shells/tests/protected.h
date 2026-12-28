// The op 254 records of PROTECTED.md.
#pragma once
#include "tls_api.h"
#include <elf.h>
#include <fcntl.h>
#include <stddef.h>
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
// holds it. Its code digest comes from `.note.hirsel.secret-fns`, and its descriptor row sits in
// the qualified table followed by `{count, first}` and the names.
__attribute__((unused)) static Kernel shipped(const char *program, const char *name, uint32_t *depth) {
    struct stat file;
    int fd = open(program, O_RDONLY);
    assert(fd >= 0 && !fstat(fd, &file) && file.st_size >= (off_t)sizeof(Elf64_Ehdr));
    size_t size = (size_t)file.st_size;
    const uint8_t *image = mmap(0, size, PROT_READ, MAP_PRIVATE, fd, 0);
    assert(image != MAP_FAILED);
    const Elf64_Ehdr *head = (const Elf64_Ehdr *)image;
    assert(!memcmp(head->e_ident, ELFMAG, SELFMAG) && head->e_ident[EI_CLASS] == ELFCLASS64 &&
           head->e_ident[EI_DATA] == ELFDATA2LSB);
    assert(head->e_shentsize == sizeof(Elf64_Shdr) && head->e_shnum && head->e_shstrndx < head->e_shnum);
    assert(head->e_shoff <= size && (size_t)head->e_shnum * sizeof(Elf64_Shdr) <= size - head->e_shoff);
    const Elf64_Shdr *secs = (const Elf64_Shdr *)(image + head->e_shoff);
    const Elf64_Shdr *shstr = &secs[head->e_shstrndx];
    assert(shstr->sh_offset <= size && shstr->sh_size <= size - shstr->sh_offset);
    const char *shnames = (const char *)(image + shstr->sh_offset);
    static const char note_name[] = ".note.hirsel.secret-fns";
    const Elf64_Shdr *note_sec = 0;
    for (uint16_t i = 0; i < head->e_shnum; i++) {
        if (secs[i].sh_name >= shstr->sh_size || shstr->sh_size - secs[i].sh_name < sizeof note_name) continue;
        if (memcmp(shnames + secs[i].sh_name, note_name, sizeof note_name)) continue;
        assert(!note_sec && secs[i].sh_type == SHT_NOTE);
        note_sec = &secs[i];
    }
    assert(note_sec && note_sec->sh_offset <= size && note_sec->sh_size <= size - note_sec->sh_offset &&
           note_sec->sh_size >= 20);
    const uint8_t *note = image + note_sec->sh_offset;
    uint32_t namesz, descsz, kind;
    memcpy(&namesz, note, 4);
    memcpy(&descsz, note + 4, 4);
    memcpy(&kind, note + 8, 4);
    assert(namesz == 7 && kind == 2 && !memcmp(note + 12, "Hirsel\0\0", 8));
    assert(descsz <= note_sec->sh_size - 20 && note_sec->sh_size - 20 - descsz <= 3);
    const uint8_t *p = note + 20, *pend = p + descsz;
    uint32_t note_count;
    assert(pend - p >= 4);
    memcpy(&note_count, p, 4);
    p += 4;
    size_t name_len = strlen(name);
    uint8_t digest[32];
    int found_note = 0;
    for (uint32_t i = 0; i < note_count; i++) {
        uint32_t len;
        assert(pend - p >= 4);
        memcpy(&len, p, 4);
        p += 4;
        assert((size_t)(pend - p) >= (size_t)len + 32);
        if (len == name_len && !memcmp(p, name, name_len)) {
            assert(!found_note);
            memcpy(digest, p + len, 32);
            found_note = 1;
        }
        p += (size_t)len + 32;
    }
    assert(p == pend && found_note);
    assert(head->e_phentsize == sizeof(Elf64_Phdr) && head->e_phoff <= size &&
           (size_t)head->e_phnum * sizeof(Elf64_Phdr) <= size - head->e_phoff);
    const Elf64_Phdr *part = (const Elf64_Phdr *)(image + head->e_phoff);
    Row chosen = {0};
    int found_row = 0;
    for (int i = 0; i < head->e_phnum; i++) {
        if (part[i].p_type != PT_LOAD || (part[i].p_flags & PF_X)) continue;
        assert(part[i].p_offset <= size && part[i].p_filesz <= size - part[i].p_offset);
        const uint8_t *seg = image + part[i].p_offset, *seg_end = seg + part[i].p_filesz;
        const uint8_t *cur = image + ((part[i].p_offset + 7) & ~(size_t)7);
        for (; cur + sizeof(Row) <= seg_end; cur += 8) {
            Row cand;
            memcpy(&cand, cur, sizeof cand);
            if (cand.version != 3 || cand.name_len != name_len || cand.zero[0] || cand.zero[1]) continue;
            if (memcmp(cand.implementation, digest, 32)) continue;
            for (const uint8_t *tp = cur + sizeof(Row); tp + 16 <= seg_end; tp += sizeof(Row)) {
                Word after = (Word)(tp - (cur + sizeof(Row))) / sizeof(Row);
                Word count, first;
                memcpy(&count, tp, 8);
                memcpy(&first, tp + 8, 8);
                if (!count || count <= after || count > (Word)(tp - seg) / sizeof(Row)) continue;
                const uint8_t *rows_base = tp - count * sizeof(Row);
                Word row0_name;
                memcpy(&row0_name, rows_base + offsetof(Row, name), 8);
                Word names_start = first + count * sizeof(Row) + 16;
                if (row0_name != names_start || (Word)cand.name < names_start) continue;
                Word name_off = (Word)cand.name - first;
                if (name_off + name_len <= (Word)(seg_end - rows_base) &&
                    !memcmp(rows_base + name_off, name, name_len)) {
                    assert(!found_row);
                    chosen = cand;
                    found_row = 1;
                    break;
                }
            }
        }
    }
    assert(found_row && chosen.version == 3 && chosen.depth);
    assert(chosen.inputs == 2 && !chosen.outputs && chosen.disclosed == 1 && chosen.stage == 1);
    *depth = chosen.depth;
    for (int i = 0; i < head->e_phnum; i++) {
        Word at = (Word)chosen.entry - part[i].p_vaddr;
        if (part[i].p_type != PT_LOAD || !(part[i].p_flags & PF_X) || at >= part[i].p_filesz) continue;
        uint8_t *code = mmap(0, part[i].p_filesz, PROT_READ | PROT_EXEC, MAP_PRIVATE, fd, part[i].p_offset);
        assert(code != MAP_FAILED);
        return (Kernel)(code + at);
    }
    assert(!"the kernel is in no executable segment");
}
