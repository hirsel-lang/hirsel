/* Leave the application alone in the final RW load, directly after RELRO.
   Its backing can then move and grow without moving any runtime address. */
SECTIONS {
  .data : { *(.data) }
  .got.plt : { *(.got.plt) }
  .bss : { *(.bss) }
} INSERT BEFORE .tdata;
SECTIONS { .hirsel_atom_data ALIGN(ADDR(.relro_padding) + SIZEOF(.relro_padding), CONSTANT(MAXPAGESIZE)) : { *(.hirsel_atom_data) } } INSERT AFTER .relro_padding;
