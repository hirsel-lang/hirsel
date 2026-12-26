#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

// The order comes from the compiler's native_launcher declarations.
int main(int argc, char **argv) {
    assert(argc == 2);
    FILE *map = fopen(argv[1], "r");
    assert(map);
    char wanted[128], line[256];
    int count = 0;
    while (scanf("%127s", wanted) == 1) {
        rewind(map);
        int found = 0;
        while (fgets(line, sizeof line, map)) {
            unsigned long addr;
            char kind, name[128];
            if (sscanf(line, "%lx %c %127s", &addr, &kind, name) != 3) continue;
            if (strcmp(wanted, name + (name[0] == '_'))) continue;
            assert(count < 3 || kind == 'T');
            assert(!found && addr && fwrite(&addr, 8, 1, stdout) == 1);
            found = 1;
        }
        assert(found);
        count++;
    }
    assert(count == 40);
    fclose(map);
}
