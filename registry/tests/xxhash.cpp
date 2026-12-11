#include <xxhash.h>
#include <iostream>
int main() {
    const char text[] = "cxpm";
    XXH64_hash_t h = XXH3_64bits(text, sizeof text - 1);
    std::cout << "xxh3 " << std::hex << h << '\n';
}
