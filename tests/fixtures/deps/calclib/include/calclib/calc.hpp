#pragma once
#include <string>

namespace calclib {
// Requires CALCLIB_LOUD, which consumers only get from calclib.pc.
#ifndef CALCLIB_LOUD
#error "CALCLIB_LOUD is not defined: pkg-config flags were not applied"
#endif
std::string describe(int a, int b);
}
