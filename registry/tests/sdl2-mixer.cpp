// sdl2-mixer: SDL2_mixer is linked and reports its version.
#include <SDL2/SDL.h>
#include <SDL2/SDL_mixer.h>
#include <iostream>
// SDL's usual main (SDL2main runs it on Windows): it must return a value.
int main(int, char*[]) {
    const SDL_version* v = Mix_Linked_Version();
    std::cout << "SDL_mixer " << int(v->major) << '.' << int(v->minor) << '\n';
    return v->major == 2 ? 0 : 1;
    return 0;
}
