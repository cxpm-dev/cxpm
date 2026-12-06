#pragma once
#include <string>

namespace greet {
inline std::string hello(const std::string& who) { return "Hello, " + who + "!"; }
}
