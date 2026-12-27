#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static FILE *open_file(const char *id, const char *suffix) {
    char name[80];
    snprintf(name, sizeof name, "%s.%s", id, suffix);
    FILE *f = fopen(name, "wb");
    if (!f) abort();
    return f;
}

static FILE *begin(const char *id, const char *pattern) {
    FILE *f = open_file(id, "re");
    fputs(pattern, f);
    if (fclose(f)) abort();
    return open_file(id, "txt");
}

static void fill(FILE *f, int n, const char *pool) {
    size_t len = strlen(pool);
    for (int i = 0; i < n; ++i) fputc(pool[lrand48() % len], f);
}

int main(void) {
    srand48(0x24ad683);
    const char *letters = "abcdefghijklmnopqrstuvwxyz";
    const char *mixed = "abcdefghijklmnopqrstuvwxyz0123456789";
    FILE *f = begin("branches", "[a-c][w-z][0-6]|[d-f][3-9][q-z]|[g-i][a-l][k-p]|"
                    "[j-l][0-9][a-f]|[m-o][c-k][a-d]|[p-r][u-z][0-8]|"
                    "[s-u][h-n][p-z]|[v-x][0-8][j-s]|[yz0][j-o][1-5]|"
                    "[1-3][a-l][2-7]|[4-6][o-s][k-q]|[7-9][f-m][0-6]");
    fill(f, 1048576, mixed);
    fclose(f);

    f = begin("bounded", "[a-z]{5,17}[0-9]{2,6}[a-z]{3,8}");
    fill(f, 1048576, mixed);
    fclose(f);

    f = begin("churn", "[ab]*a[ab]{14}");
    for (int i = 0; i < 128; ++i) {
        fill(f, 90, "ab");
        fill(f, 2048, "b");
        fputc('a', f);
        fill(f, 14, "ab");
        fputc(' ', f);
    }
    fclose(f);

    f = begin("reverse", "[a-z0-9]+[A-Z]{2,8}");
    for (int i = 0; i < 2048; ++i) {
        fill(f, 1024, mixed);
        fputs("XYZ ", f);
    }
    fclose(f);

    f = begin("nested", "(([a-z]+)([a-z0-9]+))([0-9]+)?");
    for (int i = 0; i < 4096; ++i) {
        fill(f, 20, letters);
        fill(f, 6, mixed);
        fputs("  ", f);
    }
    fclose(f);

    f = begin("optional", "^(a?)(a?)(a?)(a?)(a?)(a?)(a?)(a?)"
              "(a?)(a?)(a?)(a?)(a?)(a?)(a?)(a?)a{16}$");
    fill(f, 16, "a");
    fclose(f);

    f = begin("unicode", "((\\p{Greek}+)(\\p{L}+))([0-9]+)?");
    const char *words[] = {"αβγδεąż42 ", "東京です ", "κόσμος ", "中文 ", "ΩΩκπβζ運9 "};
    for (int i = 0; i < 8192; ++i) fputs(words[lrand48() % 5], f);
    fclose(f);

    f = begin("boundary", "\\b[a-zA-Z0-9]{4,12}\\b");
    fill(f, 1048576, "abcde01234567_XY,. ");
    fclose(f);

    f = begin("classes", "[a-zA-Z]{3,9}[^a-zA-Z0-9]{1,3}[0-9]{2,5}");
    fill(f, 1048576, "abcdefgXYZ01234,./-");
    fclose(f);

    f = begin("reference", "\\b([a-z]{3,8})[.,:]\\1\\b");
    for (int i = 0; i < 4096; ++i) {
        char word[7] = {0};
        for (int j = 0; j < 6; ++j) word[j] = letters[lrand48() % 26];
        fprintf(f, "%s:%s ", word, i % 3 ? word : "other");
    }
    fclose(f);

    f = begin("partitions", "^(([a-z]+)+[0-9]|[a-z]+[^a-z])$");
    fill(f, 14, letters);
    fputc('!', f);
    fclose(f);

    f = begin("literal", "connection");
    for (int i = 0; i < 2048; ++i) {
        fill(f, 502, mixed);
        fputs("connection", f);
    }
    fclose(f);

    f = begin("short", "connection");
    fputs("19:42:58 network: accepting connection from client", f);
    fclose(f);

    f = begin("prefix", "user-[0-9]{3,8}");
    for (int i = 0; i < 16384; ++i) {
        fill(f, 54, mixed);
        fputs(i % 4 ? "user-1037 " : "user-name ", f);
    }
    fclose(f);

    f = begin("tiny", "user-[0-9]{3,8}");
    fputs("user-name=user-28466 active", f);
    fclose(f);

    const char *colors[] = {"red", "orange", "yellow", "green", "blue", "purple",
                             "white", "black", "silver", "gold"};
    const char *items[] = {"box", "line", "list", "card", "tag", "icon", "page", "link",
                           "text", "edge", "node", "label", "tab", "bar", "rule", "menu",
                           "pane", "cell", "button", "badge"};
    for (int kind = 0; kind < 2; ++kind) {
        const char *id = kind ? "many" : "ten";
        int count = kind ? 200 : 10;
        f = open_file(id, "re");
        for (int j = 0; j < count; ++j) {
            if (j) fputc('|', f);
            fputs(colors[j % 10], f);
            if (kind) fprintf(f, "-%s", items[j / 10]);
        }
        fclose(f);
        f = open_file(id, "txt");
        for (int i = 0; i < 4096; ++i) {
            fill(f, 244, letters);
            fprintf(f, " %s", colors[lrand48() % 10]);
            if (kind) fprintf(f, "-%s", i % 4 ? items[lrand48() % 20] : "other");
            fputc(' ', f);
        }
        fclose(f);
    }

    f = begin("folded", "(?i)warning");
    for (int i = 0; i < 4096; ++i) {
        fill(f, 248, mixed);
        fputs(i % 3 == 0 ? "WARNING " : i % 3 == 1 ? "Warning " : "warning ", f);
    }
    fclose(f);

    f = begin("absent", "request-timeout");
    fill(f, 4194304, "abcdefghijklmnopqrstuvwxyz0123456789 -:");
    return fclose(f) || ferror(stdout);
}
