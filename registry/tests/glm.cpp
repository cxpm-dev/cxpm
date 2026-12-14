#include <glm/glm.hpp>
#include <glm/gtx/string_cast.hpp>  // experimental: needs GLM_ENABLE_EXPERIMENTAL
#include <iostream>
int main() {
    glm::vec3 v = glm::vec3(1, 2, 3) * 2.0f;
    std::cout << glm::to_string(v) << (v.z == 6.0f ? " ok" : " bad") << '\n';
}
