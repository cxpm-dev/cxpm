#include <absl/strings/str_cat.h>
#include <absl/strings/str_join.h>
#include <iostream>
#include <vector>
int main() {
    std::vector<int> v{1, 2, 3};
    std::cout << absl::StrCat("abseil ", absl::StrJoin(v, ",")) << '\n';
}
