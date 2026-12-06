#include <iostream>
#include <nlohmann/json.hpp>
int main() { std::cout << nlohmann::json::parse(R"({"r":"ok"})")["r"].get<std::string>() << '\n'; }
