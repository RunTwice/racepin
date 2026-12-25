#include <cstdio>

extern "C" __attribute__((noinline)) void commit_prepare() {
    asm volatile("" ::: "memory");
}

int main() {
    std::fprintf(stderr, "worker: entering commit_prepare\n");
    commit_prepare();
    std::fprintf(stderr, "worker: committed\n");
    return 0;
}
