/* Leave the application alone in the final RW load, directly after RELRO.
   Zero-import shells link no runtime .tdata, so place CRT RW data before .init_array. */
SECTIONS {
  .data : { *(.data) }
  .got.plt : { *(.got.plt) }
  .bss : { *(.bss) }
} INSERT BEFORE .init_array;
SECTIONS { .hirsel_atom_data ALIGN(ADDR(.relro_padding) + SIZEOF(.relro_padding), CONSTANT(MAXPAGESIZE)) : { *(.hirsel_atom_data) } } INSERT AFTER .relro_padding;
