/* Leave room for the two PT_LOAD entries appended by bind_launcher_elf. */
SECTIONS {
    . = ALIGN(4096);
    .note.gnu.property : { *(.note.gnu.property) }
    .note.ABI-tag : { *(.note.ABI-tag) }
} INSERT BEFORE .rela.plt;
