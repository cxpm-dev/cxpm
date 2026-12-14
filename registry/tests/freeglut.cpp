// freeglut: links and answers a query (no window: CI has no display).
#include <GL/glut.h>
#include <iostream>
int main() {
    std::cout << "freeglut ms: " << glutGet(GLUT_ELAPSED_TIME) << '\n';
}
