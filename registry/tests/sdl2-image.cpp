// sdl2-image: SDL2_image is linked and reports its version.
#define SDL_MAIN_HANDLED
#include <SDL2/SDL.h>
#include <SDL2/SDL_image.h>
#include <iostream>
int main() {
    const SDL_version* v = IMG_Linked_Version();
    std::cout << "SDL_image " << int(v->major) << '.' << int(v->minor) << '\n';
    return v->major == 2 ? 0 : 1;
}
