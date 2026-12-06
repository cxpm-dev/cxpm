#include <iostream>
#include <toml++/toml.hpp>
int main() { std::cout << toml::parse("r = 'ok'")["r"].value_or("bad") << '\n'; }
