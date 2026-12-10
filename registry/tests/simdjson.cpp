#include <simdjson.h>
#include <cstdint>
#include <iostream>
int main() {
    simdjson::ondemand::parser parser;
    simdjson::padded_string json(std::string_view(R"({"n": 42})"));
    auto doc = parser.iterate(json);
    int64_t n = doc["n"].get_int64();
    std::cout << n << '\n';
}
