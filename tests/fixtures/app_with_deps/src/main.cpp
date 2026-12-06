#include <iostream>

#include "mathlib/math.hpp"
#include "textlib/text.hpp"

int main() {
    std::cout << textlib::shout("cxpm") << " 2+3=" << mathlib::add(2, 3) << '\n';
}
