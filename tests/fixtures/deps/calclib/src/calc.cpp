#include "calclib/calc.hpp"

#include "mathlib/math.hpp"

namespace calclib {
std::string describe(int a, int b) {
    return std::to_string(a) + "+" + std::to_string(b) + "=" + std::to_string(mathlib::add(a, b));
}
}
