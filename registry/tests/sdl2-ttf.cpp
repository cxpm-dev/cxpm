// sdl2-ttf: start and stop the font engine (its bundled FreeType).
#include <SDL2/SDL.h>
#include <SDL2/SDL_ttf.h>
#include <iostream>
// SDL's usual main (SDL2main runs it on Windows): it must return a value.
int main(int, char*[]) {
    if (TTF_Init() != 0) return 1;
    const SDL_version* v = TTF_Linked_Version();
    std::cout << "SDL_ttf " << int(v->major) << '.' << int(v->minor) << '\n';
    TTF_Quit();
    return 0;
}
