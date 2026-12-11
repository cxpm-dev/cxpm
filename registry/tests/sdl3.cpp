#include <SDL3/SDL.h>
#include <iostream>
int main() {
    if (!SDL_Init(0)) return 1;
    int v = SDL_GetVersion();
    std::cout << "SDL " << SDL_VERSIONNUM_MAJOR(v) << '.' << SDL_VERSIONNUM_MINOR(v) << '\n';
    SDL_Quit();
}
