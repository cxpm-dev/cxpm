#include <psa/crypto.h>
#include <cstdio>
#include <iostream>
int main() {
    if (psa_crypto_init() != PSA_SUCCESS) return 1;
    const unsigned char text[] = "cxpm";
    unsigned char hash[32];
    size_t len = 0;
    if (psa_hash_compute(PSA_ALG_SHA_256, text, sizeof text - 1, hash, sizeof hash, &len) != PSA_SUCCESS)
        return 1;
    char hex[9];
    std::snprintf(hex, sizeof hex, "%02x%02x%02x%02x", hash[0], hash[1], hash[2], hash[3]);
    std::cout << "sha256 " << hex << '\n';
}
