// boost: header-only libraries plus a few compiled ones.
#include <boost/algorithm/string.hpp>
#include <boost/asio.hpp>
#include <boost/filesystem.hpp>
#include <boost/json.hpp>
#include <boost/program_options.hpp>
#include <iostream>
#include <string>
int main(int argc, char** argv) {
    namespace po = boost::program_options;
    po::options_description options("check");
    options.add_options()("name", po::value<std::string>()->default_value("boost"));
    po::variables_map vm;
    po::store(po::parse_command_line(argc, argv, options), vm);

    boost::asio::io_context io;
    int ran = 0;
    boost::asio::post(io, [&] { ran = 1; });
    io.run();

    auto value = boost::json::parse(R"({"n": 41})");
    auto n = value.at("n").as_int64() + 1;
    auto name = boost::algorithm::to_upper_copy(vm["name"].as<std::string>());
    bool here = boost::filesystem::exists(boost::filesystem::current_path());
    std::cout << name << ' ' << n << ' ' << ran << ' ' << here << '\n';
    return n == 42 && ran == 1 && here ? 0 : 1;
}
