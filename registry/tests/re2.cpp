#include <re2/re2.h>
#include <iostream>
int main() {
    int n = 0;
    if (!RE2::FullMatch("abc 123", "abc (\\d+)", &n)) return 1;
    std::cout << n << '\n';
}
