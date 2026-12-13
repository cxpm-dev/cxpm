#include <SFML/Audio.hpp>
#include <SFML/Graphics.hpp>
#include <SFML/Network.hpp>
#include <iostream>
int main() {
    // SFML 2's API. No window here (CI has no display).
    sf::Image image;
    image.create(4, 4, sf::Color::Red);
    sf::Clock clock;
    sf::IpAddress local = sf::IpAddress::LocalHost;
    std::cout << "sfml " << SFML_VERSION_MAJOR << '.' << SFML_VERSION_MINOR << ' '
              << image.getSize().x << ' ' << int(image.getPixel(1, 1).r) << ' '
              << local.toString() << ' ' << (clock.getElapsedTime() >= sf::Time::Zero) << '\n';
}
