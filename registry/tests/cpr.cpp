#include <cpr/cpr.h>
#include <iostream>
int main() {
    long status = 0;
    for (int attempt = 0; attempt < 3 && status != 200; ++attempt) {
        cpr::Response r = cpr::Head(cpr::Url{"https://example.com/"}, cpr::Timeout{20000});
        status = r.status_code;
        if (status != 200) std::cerr << "attempt " << attempt + 1 << ": " << r.error.message << '\n';
    }
    std::cout << "cpr " << status << '\n';
    return status == 200 ? 0 : 1;
}
