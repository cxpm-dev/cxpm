#include "textlib/text.hpp"

#include <cctype>
#include "greet/greet.hpp"

namespace textlib {
std::string shout(const std::string& who) {
    std::string s = greet::hello(who);
    for (char& c : s) c = static_cast<char>(std::toupper(static_cast<unsigned char>(c)));
    return s;
}
}
