cmake_minimum_required(VERSION 3.16)
project(mathlib VERSION 1.0 LANGUAGES CXX)

# Lets tests check that cmake-args reach the dependency build.
set(MATHLIB_OFFSET 0 CACHE STRING "Added to every result")

add_library(mathlib src/math.cpp)
target_compile_definitions(mathlib PRIVATE MATHLIB_OFFSET=${MATHLIB_OFFSET})
target_include_directories(mathlib PUBLIC
  $<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/include>
  $<INSTALL_INTERFACE:include>)

install(TARGETS mathlib EXPORT mathlibTargets)
install(DIRECTORY include/ DESTINATION include)
install(EXPORT mathlibTargets NAMESPACE mathlib::
  DESTINATION lib/cmake/mathlib FILE mathlibConfig.cmake)
