//! Fixed figures for `--demo` and the tests: a machine a little busy, its counters moving the same way every run.

use super::{Host, Sample};
use std::time::Duration;

const G: u64 = 1 << 30;

pub struct MemoryHost {
    n: u64,
    busy: u64,
}

pub fn create_memory_host() -> MemoryHost {
    MemoryHost { n: 0, busy: 0 }
}

impl Host for MemoryHost {
    fn sample(&mut self) -> Sample {
        let n = self.n;
        // a slow wave, so a sparkline has a shape: the same figures each run, one second apart
        let wave = [3, 5, 8, 6, 4, 7, 9, 5][(n % 8) as usize];
        self.n += 1;
        self.busy += 15 + 4 * wave;
        Sample {
            at: Duration::from_secs(n),
            cpu: Some((self.busy, self.n * 100)),
            mem: Some((14 * G + wave * (G / 8), 32 * G)),
            disk: Some((412 * G, 931 * G)),
            io: Some((n * (2 << 20), n * (340 << 10))),
            net: Some((n * (1_200 << 10), n * (85 << 10))),
        }
    }
}
