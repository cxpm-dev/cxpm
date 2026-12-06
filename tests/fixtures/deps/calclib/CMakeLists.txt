cmake_minimum_required(VERSION 3.16)
project(calclib VERSION 1.0 LANGUAGES CXX)

# A CMake package that depends on another CMake package (mathlib)
# and tells consumers about a define through pkg-config.
find_package(mathlib REQUIRED)

add_library(calclib src/calc.cpp)
target_include_directories(calclib PUBLIC
  $<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/include>
  $<INSTALL_INTERFACE:include>)
target_link_libraries(calclib PUBLIC mathlib::mathlib)
target_compile_definitions(calclib PRIVATE CALCLIB_LOUD=1)

install(TARGETS calclib)
install(DIRECTORY include/ DESTINATION include)
configure_file(calclib.pc.in calclib.pc @ONLY)
install(FILES ${CMAKE_CURRENT_BINARY_DIR}/calclib.pc DESTINATION lib/pkgconfig)
