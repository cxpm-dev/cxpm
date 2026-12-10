#include <pugixml.hpp>
#include <iostream>
int main() {
    pugi::xml_document doc;
    if (!doc.load_string("<a x='1'><b>hi</b></a>")) return 1;
    std::cout << doc.child("a").child_value("b") << ' ' << doc.child("a").attribute("x").as_int() << '\n';
}
