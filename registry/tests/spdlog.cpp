#include <fmt/format.h>
#include <spdlog/spdlog.h>
#include <iostream>
int main() {
    spdlog::info("spdlog with external fmt {}", FMT_VERSION);
    std::cout << fmt::format("{}", "ok") << '\n';
}
