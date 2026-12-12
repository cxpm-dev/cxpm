// sdl2-ttf: start and stop the font engine (its bundled FreeType).
#define SDL_MAIN_HANDLED
#include <SDL2/SDL.h>
#include <SDL2/SDL_ttf.h>
#include <iostream>
int main() {
    if (TTF_Init() != 0) return 1;
    const SDL_version* v = TTF_Linked_Version();
    std::cout << "SDL_ttf " << int(v->major) << '.' << int(v->minor) << '\n';
    TTF_Quit();
}
