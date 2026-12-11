#define STB_SPRINTF_IMPLEMENTATION
#include "stb_sprintf.h"
#define STB_IMAGE_IMPLEMENTATION
#include "stb_image.h"
#include <iostream>
int main() {
    char text[64];
    stbsp_snprintf(text, sizeof text, "stb %d", 42);
    const unsigned char not_an_image[] = {1, 2, 3};
    int w, h, n;
    unsigned char* pixels = stbi_load_from_memory(not_an_image, 3, &w, &h, &n, 0);
    std::cout << text << ' ' << (pixels == nullptr) << '\n';
}
