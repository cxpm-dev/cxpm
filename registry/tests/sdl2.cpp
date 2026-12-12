// sdl2: initialize SDL and print its version.
#include <SDL2/SDL.h>
#include <iostream>
// SDL's usual main (SDL2main runs it on Windows): it must return a value.
int main(int, char*[]) {
    if (SDL_Init(0) != 0) return 1;
    SDL_version v;
    SDL_GetVersion(&v);
    std::cout << "SDL " << int(v.major) << '.' << int(v.minor) << '\n';
    SDL_Quit();
    return 0;
}
