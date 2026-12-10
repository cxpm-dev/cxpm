#include <range/v3/all.hpp>
#include <iostream>
#include <vector>
int main() {
    std::vector<int> v{1, 2, 3, 4};
    auto squares = v | ranges::views::transform([](int x) { return x * x; });
    std::cout << ranges::accumulate(squares, 0) << '\n';
}
