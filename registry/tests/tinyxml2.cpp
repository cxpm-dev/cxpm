#include <tinyxml2.h>
#include <iostream>
int main() {
    tinyxml2::XMLDocument doc;
    if (doc.Parse("<a><b>hi</b></a>") != tinyxml2::XML_SUCCESS) return 1;
    std::cout << doc.FirstChildElement("a")->FirstChildElement("b")->GetText() << '\n';
}
