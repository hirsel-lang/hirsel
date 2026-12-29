#include "sqlite3.h"
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static sqlite3 *db;

static void check(int rc) {
    if (rc != SQLITE_OK) {
        fprintf(stderr, "fixture: %s\n", sqlite3_errmsg(db));
        exit(1);
    }
}

static uint64_t next(void) {
    static uint64_t state = 0x53514c33;
    uint64_t z = (state += UINT64_C(0x9e3779b97f4a7c15));
    z = (z ^ (z >> 30)) * UINT64_C(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)) * UINT64_C(0x94d049bb133111eb);
    return z ^ (z >> 31);
}

static void populate(const char *sql, int count, const char *prefix, int orders) {
    static const char *status[] = {"paid", "sent", "open", "void"};
    sqlite3_stmt *s;
    check(sqlite3_prepare_v2(db, sql, -1, &s, NULL));
    for (int id = 1; id <= count; ++id) {
        uint8_t payload[112];
        for (size_t j = 0; j < sizeof payload; j += 8) {
            uint64_t x = next();
            for (int k = 0; k < 8; ++k) payload[j + k] = x >> (8 * k);
        }
        char label[64];
        int n = snprintf(label, sizeof label, "%s-%d-λ", prefix, id);
        check(sqlite3_bind_int64(s, 1, id));
        check(sqlite3_bind_blob(s, 2, payload, sizeof payload, SQLITE_TRANSIENT));
        if (orders && id % 17 == 0) check(sqlite3_bind_null(s, 3));
        else check(sqlite3_bind_text(s, 3, label, n, SQLITE_TRANSIENT));
        if (orders) {
            check(sqlite3_bind_int64(s, 4, 1 + next() % 10000));
            if (id % 7 == 0) check(sqlite3_bind_null(s, 5));
            else check(sqlite3_bind_int64(s, 5, 1 + next() % 30000));
            check(sqlite3_bind_text(s, 6, status[next() % 4], -1, SQLITE_STATIC));
            check(sqlite3_bind_int64(s, 7, (int64_t)(next() % 100000) - 50000));
            check(sqlite3_bind_double(s, 8, (double)(next() >> 11) * 0x1p-53));
        }
        if (sqlite3_step(s) != SQLITE_DONE) check(sqlite3_errcode(db));
        check(sqlite3_reset(s));
    }
    check(sqlite3_finalize(s));
}

int main(void) {
    check(sqlite3_open("fixture.tmp", &db));
    check(sqlite3_exec(db,
        "PRAGMA page_size=4096; BEGIN;"
        "CREATE TABLE accounts(id INTEGER PRIMARY KEY,payload BLOB,name TEXT);"
        "CREATE TABLE items(id INTEGER PRIMARY KEY,payload BLOB,label TEXT);"
        "CREATE TABLE orders(id INTEGER PRIMARY KEY,payload BLOB,note TEXT,"
        "account_id INTEGER,item_id INTEGER,status TEXT,total INTEGER,score REAL);",
        NULL, NULL, NULL));
    populate("INSERT INTO accounts VALUES(?1,?2,?3)", 10000, "Köln", 0);
    populate("INSERT INTO items VALUES(?1,?2,?3)", 30000, "茶", 0);
    populate("INSERT INTO orders VALUES(?1,?2,?3,?4,?5,?6,?7,?8)", 60000, "café", 1);
    check(sqlite3_exec(db,
        "CREATE INDEX by_total ON orders(status,total);"
        "CREATE INDEX by_account ON orders(account_id);"
        "CREATE VIEW catalogue AS SELECT id,'I' AS kind,label FROM items WHERE id<=256"
        " UNION ALL SELECT id,'A' AS kind,name FROM accounts WHERE id<=256;"
        "COMMIT;", NULL, NULL, NULL));
    check(sqlite3_close(db));
    return 0;
}
