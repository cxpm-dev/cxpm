#include <cblas.h>
#include <iostream>
int main() {
    double x[] = {1, 2, 3};
    std::cout << "openblas " << cblas_ddot(3, x, 1, x, 1) << '\n';
}
