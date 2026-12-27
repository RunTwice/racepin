# How can a mutex still allow two withdrawals from the same balance?

In this C++ example, the lock protects each access to the account balance. The first thread releases it between checking the balance and deducting the money. During that interval another thread can spend the same funds.

| Step | First thread | Second thread | Balance |
| --- | --- | --- | ---: |
| 1 | Checks that 80 is available, then releases the lock | Waiting | 100 |
| 2 | Paused after its check | Checks and withdraws 80 | 20 |
| 3 | Uses its earlier decision to withdraw 80 | Finished | **−60** |

## Read the result

With racepin v0.1.3 on Linux x86_64, follow the [installation instructions](../../README.md#install) and [quick start](../../README.md#quick-start--runnable-examples).

```sh
# From the repository root
bash examples/01-cpp-check-then-act/run.sh
```

The [script](run.sh) compiles the demonstration once. It expects five normal runs to exit 0 and the controlled run to expose the overdraft.

The scheduling result and the program result answer different questions.

- `triggered` with `rendezvous_count >= 1` confirms that both threads reached the test points.
- `exit_code: 42` is the error convention of [this sample](bank_race.cpp). Its `OVERDRAFT_BUG` message reports the negative balance.
- `not_triggered` leaves the intended order untested. If the host cannot trace the child, the experiment also remains inconclusive.

## What would count as evidence for a fix?

A candidate change could check the current balance and deduct under a single lock. Adapt the test points if that change removes the old gap. Verify that the program completes, at most one withdrawal succeeds and the resulting balance is 20. The bundled script tests only the original failure. A regression test for the fix needs new assertions because this script explicitly expects exit 42.

[Source at v0.1.3](https://github.com/RunTwice/racepin/blob/v0.1.3/examples/01-cpp-check-then-act/bank_race.cpp) · [Back to racepin](../../README.md)
