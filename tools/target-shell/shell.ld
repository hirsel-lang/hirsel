SECTIONS { .hirsel_atom_data ALIGN(ADDR(.relro_padding) + SIZEOF(.relro_padding), CONSTANT(MAXPAGESIZE)) : { *(.hirsel_atom_data) } } INSERT AFTER .relro_padding;
