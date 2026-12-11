#include <zstd.h>
#include <cstring>
#include <iostream>
#include <vector>
int main() {
    const char text[] = "hello hello hello hello hello";
    std::vector<char> packed(ZSTD_compressBound(sizeof text));
    size_t n = ZSTD_compress(packed.data(), packed.size(), text, sizeof text, 3);
    if (ZSTD_isError(n)) return 1;
    char back[sizeof text];
    if (ZSTD_decompress(back, sizeof back, packed.data(), n) != sizeof text) return 1;
    std::cout << ZSTD_versionString() << ' ' << back << '\n';
}
