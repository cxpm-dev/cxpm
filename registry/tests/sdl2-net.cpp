// sdl2-net: start and stop the networking layer.
#include <SDL2/SDL.h>
#include <SDL2/SDL_net.h>
#include <iostream>
// SDL's usual main (SDL2main runs it on Windows): it must return a value.
int main(int, char*[]) {
    if (SDLNet_Init() != 0) return 1;
    std::cout << "SDL_net ok\n";
    SDLNet_Quit();
    return 0;
}
