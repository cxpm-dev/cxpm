// No main(): it comes from gtest_main.
#include <gmock/gmock.h>
#include <gtest/gtest.h>
TEST(Addition, Works) { EXPECT_THAT(1 + 1, testing::Eq(2)); }
