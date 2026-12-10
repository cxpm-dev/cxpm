#include <ftxui/dom/elements.hpp>
#include <ftxui/screen/screen.hpp>
#include <iostream>
int main() {
    using namespace ftxui;
    auto doc = hbox({text("cx"), text("pm")});
    auto screen = Screen::Create(Dimension::Fixed(4), Dimension::Fixed(1));
    Render(screen, doc);
    std::cout << screen.ToString() << '\n';
}
