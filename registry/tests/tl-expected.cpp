#include <tl/expected.hpp>
#include <iostream>
#include <string>
tl::expected<int, std::string> half(int x) {
    if (x % 2) return tl::make_unexpected("odd");
    return x / 2;
}
int main() { std::cout << half(4).value() << ' ' << half(3).error() << '\n'; }
