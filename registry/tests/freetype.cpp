// freetype: start the library and print its version.
#include <ft2build.h>
#include FT_FREETYPE_H
#include <iostream>
int main() {
    FT_Library lib;
    if (FT_Init_FreeType(&lib)) return 1;
    FT_Int major, minor, patch;
    FT_Library_Version(lib, &major, &minor, &patch);
    std::cout << "FreeType " << major << '.' << minor << '\n';
    FT_Done_FreeType(lib);
}
