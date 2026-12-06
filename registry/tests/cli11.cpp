#include <CLI/CLI.hpp>
#include <iostream>
int main(int argc, char** argv) {
    CLI::App app{"test"};
    std::string word = "ok";
    app.add_option("--word", word);
    CLI11_PARSE(app, argc, argv);
    std::cout << word << '\n';
}
