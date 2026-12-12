// sdl2-net: start and stop the networking layer.
#define SDL_MAIN_HANDLED
#include <SDL2/SDL.h>
#include <SDL2/SDL_net.h>
#include <iostream>
int main() {
    if (SDLNet_Init() != 0) return 1;
    std::cout << "SDL_net ok\n";
    SDLNet_Quit();
}
