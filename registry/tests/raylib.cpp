#include <raylib.h>
#include <iostream>
int main() {
    // No window here (CI has no display): text helpers work without one.
    std::cout << "raylib " << RAYLIB_VERSION << ' ' << TextFormat("%d", 42) << '\n';
}
