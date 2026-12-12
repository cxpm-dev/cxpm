// blake3: hash a string.
#include <blake3.h>
#include <cstdio>
int main() {
    blake3_hasher hasher;
    blake3_hasher_init(&hasher);
    blake3_hasher_update(&hasher, "abc", 3);
    unsigned char out[BLAKE3_OUT_LEN];
    blake3_hasher_finalize(&hasher, out, BLAKE3_OUT_LEN);
    std::printf("%02x%02x\n", out[0], out[1]);  // 6437
    return out[0] == 0x64 ? 0 : 1;
}
