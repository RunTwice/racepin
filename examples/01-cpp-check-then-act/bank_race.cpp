#include <chrono>
#include <cstdio>
#include <mutex>
#include <thread>

std::mutex mu;
int balance = 100;

extern "C" __attribute__((noinline)) void before_deduct() {
    asm volatile("" ::: "memory");
}

extern "C" __attribute__((noinline)) void concurrent_withdraw() {
    asm volatile("" ::: "memory");
}

void thread_a() {
    bool ok = false;
    {
        std::lock_guard<std::mutex> lk(mu);
        ok = (balance >= 80);
    }
    if (ok) {
        before_deduct();  // Check-then-act gap: lock was released after reading balance.
        std::lock_guard<std::mutex> lk(mu);
        balance -= 80;
    }
}

void thread_b() {
    // Natively thread_a finishes long before thread_b starts, hiding the race.
    std::this_thread::sleep_for(std::chrono::milliseconds(10));
    concurrent_withdraw();
    std::lock_guard<std::mutex> lk(mu);
    if (balance >= 80) {
        balance -= 80;
    }
}

int main() {
    std::thread ta(thread_a);
    std::thread tb(thread_b);
    ta.join();
    tb.join();
    if (balance < 0) {
        std::fprintf(stderr, "OVERDRAFT_BUG balance=%d\n", balance);
        return 42;
    }
    return 0;
}
