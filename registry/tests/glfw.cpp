#define GLFW_INCLUDE_NONE
#include <GLFW/glfw3.h>
#include <iostream>
int main() {
    int major = 0, minor = 0, rev = 0;
    glfwGetVersion(&major, &minor, &rev);
    std::cout << "glfw " << major << '.' << minor << '.' << rev << '\n';
}
