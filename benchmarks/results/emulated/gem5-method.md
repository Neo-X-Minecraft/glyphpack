# ARM out-of-order timing with a cache hierarchy

On 4 KiB of random bytes, the candidate took **10.98% more modeled time** for sampled automatic Pair packing even though it retired 11,088 fewer instructions. On 4 KiB of zeros the same operation took **84.14% less time**. Fixed-mask ANS on repeated JSON took **15.47% less time**. These timings apply to the measured binaries on the configured Neoverse V2 model. [Complete counters and packet hashes](gem5.csv)

| 4 KiB secure input | v1.0.1 cycles | Candidate cycles | v1.0.1 model µs | Candidate model µs | Release ÷ candidate |
| --- | ---: | ---: | ---: | ---: | ---: |
| Pair, random, automatic mask | 1,446,432 | 1,605,259 | 723.216 | 802.6295 | 0.901× |
| Pair, zeros, automatic mask | 196,155 | 31,102 | 98.0775 | 15.551 | 6.307× |
| ANS, repeated JSON, mask zero | 72,711 | 61,462 | 36.3555 | 30.731 | 1.183× |

The random Pair case generated 424,794 L1 instruction-cache demand accesses in the release and 556,175 in the candidate. The model reported 425,093 and 556,534 instruction-cache stall cycles respectively. The L1 instruction cache missed three times in the release and twice in the candidate. Both versions incurred two L2 demand misses. This measurement shows higher instruction-fetch traffic and stalls for this binary layout. Several pipeline effects can contribute to the cycle difference. [Cache and pipeline counters](gem5.csv)

## Model

gem5 26.0.0.0 executed the AArch64 ELF directly in syscall-emulation mode. The configured 2 GHz clock advances by one cycle per 500 simulated picoseconds. The simulator's clock has a 1 ps tick, and every elapsed interval matched the CPU cycle counter multiplied by 500. One upstream Neoverse V2 out-of-order CPU connected to its upstream 64 KiB, eight-way L1 instruction and data caches, shared 2 MiB eight-way L2, and a single DDR3-1600 channel. L1 data prefetchers and the TAGE-based branch predictor used the model defaults. The CPU used its coupled fetch front end. The simulated memory range matched the 8 GiB DRAM configuration. This represents a modeled server core, while the prior native wall-clock results used a mobile ARM64 processor. [gem5 CPU and caches](https://github.com/gem5/gem5/blob/v26.0.0.0/configs/common/cores/arm/neoverse_v2.py) · [System configuration](../../emulated/gem5/system.py)

## Timing and verification

Both revisions used the same eight-argument native harness, generated input, prebuilt options, secure integrity and owned output. Two unmeasured encodes of the same input warmed the pipeline, caches, predictor and allocator. The build inserted standard gem5 workbegin and workend instructions around the existing measured call in a generated copy of the harness. It used the same optimized single-threaded Cortex-A76 libraries as the Callgrind suite. At workbegin the simulator reset statistics while preserving machine state. At workend it saved the tick delta and dumped statistics. The guest then wrote the entire packet and exited. Input generation, runtime initialization, warmup and packet export occurred outside the interval. The interval includes the measured call and boundary instructions. [Guest build](../../emulated/gem5/build.sh) · [AArch64 gem5 work-item ABI](https://github.com/gem5/gem5/blob/v26.0.0.0/util/m5/src/abi/arm64/m5op.S)

Each revision and input ran twice in fresh simulator processes. For the second pass the release simulator and a CPU competitor shared host CPU 4. The candidate simulator and a second competitor shared host CPU 5. All six timing intervals and all 14 reported counters repeated exactly. The simulator's other non-host statistics also matched. Each pair of revisions emitted identical packets, and each repeat reproduced the entire packet. gem5 reported its usual syscall-emulation warnings for ignored Linux process-management calls and an unimplemented BTI landing-pad hint. The guest reached both markers, wrote its output and exited successfully in every run. [Comparison driver](../../emulated/gem5/run.py)

## Reproduce

Use the same rustc 1.99.1 ARM64 toolchain as the native suite, Python 3 and an ARM-enabled gem5 v26.0.0.0 binary with its matching upstream `configs` directory. The measured simulator came from the AArch64 GNU Guix binary distribution. Set `GEM5` to the executable and `GEM5_CONFIGS` to the configuration directory. For a Guix install, the latter is `$(guix build gem5)/share/gem5/configs`. [GNU Guix package](https://packages.guix.gnu.org/packages/gem5)

```sh
benchmarks/emulated/build.sh generated/direct-machine/cache
benchmarks/emulated/gem5/build.sh generated/direct-machine/gem5 generated/direct-machine/cache
python3 benchmarks/emulated/gem5/run.py generated/direct-machine/gem5 --repeat-cpus 4 5
cmp generated/direct-machine/gem5/gem5.csv benchmarks/results/emulated/gem5.csv
```

For the recorded cache and predictor results, place the checkout at `/root/workspace/glyphpack` and retain the executable paths shown above. Select CPU IDs that are available on the host. Omitting `--repeat-cpus` uses normal scheduling on both passes. Each run retains its full gem5 configuration, statistics, log and output packet in the build directory. `--verify-only` rechecks two existing passes and rebuilds the CSV.

| Measured artifact | SHA-256 |
| --- | --- |
| gem5 simulator ELF | `3d7ad529a4931a9d3f1f9bab12f5a1de2bdf834128a3aee829c901f2ce5f3834` |
| Upstream Neoverse V2 model | `3dd2fceb169c1eedb4a8d8dc2daa0ac2bf38499c56a7a25387235972c912dac7` |
| Release guest ELF | `9fbfdf8dd1e52c4fdf51ac015f9ffe2af34b052015ae8204cf2bb8b3d092050f` |
| Candidate guest ELF | `2c6fe9b8fbc594fb6900824d93b9905b8f9882317ba2d708dc71b2cd4864f69f` |
| Results CSV | `ff36bb35a922d5d4133e595deebbad97c2c3e854a5d7605ee49a9bad26bec199` |

Compiler version, static runtime, linked code layout, predictor state and model configuration can all affect these numbers. The build remaps the generated Rust source filename to the recorded path because source-location strings can change ELF layout. This produced byte-identical guest executables in a second build directory. Moving those same ELFs one directory deeper changed the fixed-mask ANS result to 72,875 and 61,420 cycles, with the same retired instruction counts and packets. Both repeated runs at the new path agreed. gem5 puts the executable filename on the guest stack and returns the canonical host path for `/proc/self/exe`, so a path change can affect the modeled execution. [ARM initial stack](https://github.com/gem5/gem5/blob/v26.0.0.0/src/arch/arm/process.cc) · [gem5 executable path handling](https://github.com/gem5/gem5/blob/v26.0.0.0/src/sim/syscall_emul.hh)

The source manifest for the release and candidate libraries is recorded by the native build. [Native build and source fingerprint](cache-method.md)
