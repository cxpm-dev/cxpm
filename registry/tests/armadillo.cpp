#include <armadillo>
#include <iostream>
int main() {
    arma::mat a = {{4, 1}, {2, 3}};
    arma::vec b = {1, 2};
    arma::vec x = arma::solve(a, b);  // solve and inv need LAPACK
    arma::mat ai = arma::inv(a);
    std::cout << "armadillo " << arma::det(a) << ' ' << ai(0, 0) << ' ' << x(1) << '\n';
}
