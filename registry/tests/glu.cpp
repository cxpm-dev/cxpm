// glu: Mesa's GLU (no window needed for these calls).
#include <GL/glu.h>
#include <iostream>
int main() {
    const GLubyte* version = gluGetString(GLU_VERSION);
    std::cout << "GLU " << (version ? reinterpret_cast<const char*>(version) : "?") << ' '
              << gluErrorString(GLU_INVALID_ENUM) << '\n';
}
