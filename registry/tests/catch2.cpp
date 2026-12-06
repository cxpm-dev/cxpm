// No main(): it comes from Catch2's Catch2Main library.
#include <catch2/catch_test_macros.hpp>
TEST_CASE("addition") { REQUIRE(1 + 1 == 2); }
