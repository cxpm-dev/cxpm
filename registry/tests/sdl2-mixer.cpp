// sdl2-mixer: SDL2_mixer is linked and reports its version.
#define SDL_MAIN_HANDLED
#include <SDL2/SDL.h>
#include <SDL2/SDL_mixer.h>
#include <iostream>
int main() {
    const SDL_version* v = Mix_Linked_Version();
    std::cout << "SDL_mixer " << int(v->major) << '.' << int(v->minor) << '\n';
    return v->major == 2 ? 0 : 1;
}
