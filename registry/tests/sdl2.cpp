// sdl2: initialize SDL and print its version.
#define SDL_MAIN_HANDLED
#include <SDL2/SDL.h>
#include <iostream>
int main() {
    SDL_SetMainReady();
    if (SDL_Init(0) != 0) return 1;
    SDL_version v;
    SDL_GetVersion(&v);
    std::cout << "SDL " << int(v.major) << '.' << int(v.minor) << '\n';
    SDL_Quit();
}
