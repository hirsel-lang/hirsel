#include "duckdb.h"
#include <chrono>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <iostream>
#include <stdexcept>
#include <string>
#include <unistd.h>

using Clock = std::chrono::steady_clock;

struct Query { int id; const char *sql; };

const Query queries[] = {
    {1, "SELECT COUNT(*) FROM hits"},
    {2, "SELECT COUNT(*) FROM hits WHERE AdvEngineID <> 0"},
    {3, "SELECT SUM(AdvEngineID), COUNT(*), SUM(ResolutionWidth) FROM hits"},
    {5, "SELECT COUNT(DISTINCT UserID) FROM hits"},
    {6, "SELECT COUNT(DISTINCT SearchPhrase) FROM hits"},
    {8, "SELECT AdvEngineID, COUNT(*) AS c FROM hits WHERE AdvEngineID <> 0 GROUP BY AdvEngineID ORDER BY c DESC, AdvEngineID"},
    {13, "SELECT hex(SearchPhrase), COUNT(*) AS c FROM hits WHERE SearchPhrase <> '' GROUP BY SearchPhrase ORDER BY c DESC, SearchPhrase LIMIT 10"},
    {16, "SELECT UserID, COUNT(*) AS c FROM hits GROUP BY UserID ORDER BY c DESC, UserID LIMIT 10"},
    {20, "SELECT UserID FROM hits WHERE UserID = 435090932899640449"},
    {21, "SELECT COUNT(*) FROM hits WHERE URL LIKE '%google%'"},
};

static void perf_toggle(int argc, char **argv, int at, const char *command) {
    if (argc != at + 2) return;
    int out = open(argv[at], O_WRONLY), in = open(argv[at + 1], O_RDONLY);
    ssize_t size = strlen(command);
    char got[5] = {};
    if (out < 0 || in < 0 || write(out, command, size) != size) abort();
    for (ssize_t n = 0; n < 5;) {
        ssize_t more = read(in, got + n, 5 - n);
        if (more <= 0) abort();
        n += more;
    }
    if (memcmp(got, "ack\n", 5)) abort();
    close(out);
    close(in);
}


std::string answer(duckdb_connection con, const Query &query) {
    duckdb_result result;
    if (duckdb_query(con, query.sql, &result)) throw std::runtime_error(duckdb_result_error(&result));
    std::string text;
    for (idx_t row = 0; row < duckdb_row_count(&result); ++row) {
        for (idx_t col = 0; col < duckdb_column_count(&result); ++col) {
            char *value = duckdb_value_varchar(&result, col, row);
            if (!value) throw std::runtime_error("null");
            if (col) text += '|';
            text += value;
            duckdb_free(value);
        }
        if (query.id == 8 || query.id == 13 || query.id == 16 || query.id == 20) text += '|';
    }
    duckdb_destroy_result(&result);
    return text;
}

int main(int argc, char **argv) {
    std::string mode = argc > 2 ? argv[1] : "";
    if (mode != "answers" && (mode != "time" || argc < 5)) return 2;
    duckdb_database db;
    duckdb_connection con;
    duckdb_config config;
    if (duckdb_create_config(&config) || duckdb_set_config(config, "threads", "1") ||
        duckdb_open_ext(nullptr, &db, config, nullptr) || duckdb_connect(db, &con)) return 1;
    duckdb_destroy_config(&config);
    std::string view = "CREATE VIEW hits AS SELECT * FROM read_parquet('" + std::string(argv[2]) +
                       "', binary_as_string=true)";
    if (duckdb_query(con, view.c_str(), nullptr)) throw std::runtime_error("opening the table");
    if (mode == "answers") {
        for (auto &query : queries) std::cout << query.id << ' ' << answer(con, query) << '\n';
    } else {
        const Query *query = nullptr;
        for (auto &each : queries) if (each.id == atoi(argv[3])) query = &each;
        if (!query) return 2;
        uint64_t rounds = strtoull(argv[4], nullptr, 10);
        std::string expected = answer(con, *query);
        bool same = true;
        perf_toggle(argc, argv, 5, "enable\n");
        auto start = Clock::now();
        for (uint64_t i = 0; i < rounds; ++i) same = answer(con, *query) == expected && same;
        auto ns = std::chrono::duration_cast<std::chrono::nanoseconds>(Clock::now() - start).count();
        perf_toggle(argc, argv, 5, "disable\n");
        if (!same) return 1;
        std::cout << "{\"queries\":" << rounds << ",\"answer\":\"" << expected << "\",\"kernel_ns\":" << ns << "}\n";
    }
    duckdb_disconnect(&con);
    duckdb_close(&db);
}
