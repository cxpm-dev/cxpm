// sdl2-image: SDL2_image is linked and reports its version.
#include <SDL2/SDL.h>
#include <SDL2/SDL_image.h>
#include <iostream>
// SDL's usual main (SDL2main runs it on Windows): it must return a value.
int main(int, char*[]) {
    const SDL_version* v = IMG_Linked_Version();
    std::cout << "SDL_image " << int(v->major) << '.' << int(v->minor) << '\n';
    return v->major == 2 ? 0 : 1;
    return 0;
}
