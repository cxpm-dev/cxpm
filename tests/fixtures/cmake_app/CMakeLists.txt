cmake_minimum_required(VERSION 3.16)
project(cmake_app LANGUAGES CXX)

find_package(mathlib REQUIRED)
add_executable(cmake_app main.cpp)
target_link_libraries(cmake_app PRIVATE mathlib::mathlib)
