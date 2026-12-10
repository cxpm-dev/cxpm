#include <httplib.h>
#include <iostream>
int main() {
    httplib::Server server;
    server.Get("/hi", [](const httplib::Request&, httplib::Response& res) {
        res.set_content("hi", "text/plain");
    });
    std::cout << "httplib " << CPPHTTPLIB_VERSION << '\n';
}
