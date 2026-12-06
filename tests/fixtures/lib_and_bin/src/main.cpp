#include <print>
#include "mathlib/math.hpp"

int main() {
    std::println("2 + 3 = {}", mathlib::add(2, 3));
    std::println("4 * 5 = {}", mathlib::mul(4, 5));
}
