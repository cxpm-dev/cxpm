#include <yaml-cpp/yaml.h>
#include <iostream>
#include <string>
int main() {
    YAML::Node n = YAML::Load("{name: cxpm, count: 3}");
    std::cout << n["name"].as<std::string>() << ' ' << n["count"].as<int>() << '\n';
}
