#include <sqlite3.h>
#include <iostream>
int main() {
    sqlite3* db = nullptr;
    if (sqlite3_open(":memory:", &db) != SQLITE_OK) return 1;
    sqlite3_stmt* stmt = nullptr;
    if (sqlite3_prepare_v2(db, "SELECT 40 + 2", -1, &stmt, nullptr) != SQLITE_OK) return 1;
    if (sqlite3_step(stmt) != SQLITE_ROW) return 1;
    std::cout << "sqlite " << sqlite3_libversion() << ' ' << sqlite3_column_int(stmt, 0) << '\n';
    sqlite3_finalize(stmt);
    sqlite3_close(db);
}
