#define STB_DS_IMPLEMENTATION
#include "stb_ds.h"
#define STB_IMAGE_IMPLEMENTATION
#include "stb_image.h"
#include <iostream>
int main() {
    int* numbers = nullptr;
    arrput(numbers, 40);
    arrput(numbers, 2);
    int sum = numbers[0] + numbers[1];
    arrfree(numbers);
    const unsigned char not_an_image[] = {1, 2, 3};
    int w, h, n;
    unsigned char* pixels = stbi_load_from_memory(not_an_image, 3, &w, &h, &n, 0);
    std::cout << "stb " << sum << ' ' << (pixels == nullptr) << '\n';
}
