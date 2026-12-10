#include <zlib.h>
#include <cstring>
#include <iostream>
int main() {
    const char* text = "hello hello hello hello";
    unsigned char packed[128], back[128];
    uLongf packed_len = sizeof packed, back_len = sizeof back;
    if (compress(packed, &packed_len, reinterpret_cast<const Bytef*>(text), std::strlen(text) + 1) != Z_OK) return 1;
    if (uncompress(back, &back_len, packed, packed_len) != Z_OK) return 1;
    std::cout << zlibVersion() << ' ' << reinterpret_cast<char*>(back) << '\n';
}
