#include <benchmark/benchmark.h>
#include <iostream>
static void add(benchmark::State& state) {
    for (auto _ : state) {
        int x = 1 + 1;
        benchmark::DoNotOptimize(x);
    }
}
BENCHMARK(add)->Iterations(10);
int main() {
    char name[] = "check";
    char* argv[] = {name};
    int argc = 1;
    benchmark::Initialize(&argc, argv);
    benchmark::RunSpecifiedBenchmarks();
    benchmark::Shutdown();
    std::cout << "ok\n";
}
