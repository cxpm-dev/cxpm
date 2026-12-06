#include <glm/glm.hpp>
#include <iostream>
int main() {
    glm::vec3 v = glm::vec3(1, 2, 3) * 2.0f;
    std::cout << (v.z == 6.0f ? "ok" : "bad") << '\n';
}
