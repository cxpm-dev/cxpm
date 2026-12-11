#include <lz4.h>
#include <iostream>
int main() {
    const char text[] = "hello hello hello hello hello";
    char packed[LZ4_COMPRESSBOUND(sizeof text)];
    int n = LZ4_compress_default(text, packed, sizeof text, sizeof packed);
    if (n <= 0) return 1;
    char back[sizeof text];
    if (LZ4_decompress_safe(packed, back, n, sizeof back) != sizeof text) return 1;
    std::cout << LZ4_versionString() << ' ' << back << '\n';
}
