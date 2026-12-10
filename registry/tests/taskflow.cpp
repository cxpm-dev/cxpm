#include <taskflow/taskflow.hpp>
#include <iostream>
int main() {
    tf::Executor executor(2);
    tf::Taskflow flow;
    int a = 0, b = 0;
    auto first = flow.emplace([&] { a = 2; });
    auto second = flow.emplace([&] { b = a * 3; });
    first.precede(second);
    executor.run(flow).wait();
    std::cout << b << '\n';
}
