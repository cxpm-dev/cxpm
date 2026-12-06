#include <iostream>
#include <magic_enum.hpp>
enum class Status { ok, failed };
int main() { std::cout << magic_enum::enum_name(Status::ok) << '\n'; }
