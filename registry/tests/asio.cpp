#include <asio.hpp>
#include <iostream>
int main() {
    asio::io_context io;
    int ran = 0;
    asio::post(io, [&] { ran = 1; });
    asio::steady_timer timer(io, std::chrono::milliseconds(1));
    timer.async_wait([&](const asio::error_code&) { ran += 1; });
    io.run();
    std::cout << "asio " << ran << '\n';
}
