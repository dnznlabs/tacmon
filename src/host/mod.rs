//! The machine tacmon runs on: CPU, memory, a disk's space and the traffic of its disks and network, for the strip
//! under every monitor's header. A port, so `--demo` and the tests draw fixed figures.

mod memory;
mod proc;

use std::collections::VecDeque;
use std::path::Path;
use std::time::Duration;

/// The machine's counters at one moment. Each is `None` where it could not be read; the counters only grow.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sample {
    /// When it was taken, on the adapter's own clock: what rates are worked out over.
    pub at: Duration,
    /// Time spent busy and in all, in the kernel's ticks, over every CPU.
    pub cpu: Option<(u64, u64)>,
    /// Bytes in use and in all.
    pub mem: Option<(u64, u64)>,
    /// Bytes in use and in all on the filesystem holding the configured path.
    pub disk: Option<(u64, u64)>,
    /// Bytes read from and written to the machine's disks.
    pub io: Option<(u64, u64)>,
    /// Bytes received and sent on every interface but loopback.
    pub net: Option<(u64, u64)>,
}

pub trait Host: Send {
    fn sample(&mut self) -> Sample;
}

/// This machine, read from `/proc`, with the space measured on the filesystem holding `disk`.
pub fn create_host(disk: &Path) -> Box<dyn Host> {
    Box::new(proc::create_proc_host(disk))
}

/// Made-up figures that move a little each sample: what `--demo` and the tests read.
pub fn create_demo_host() -> Box<dyn Host> {
    Box::new(memory::create_memory_host())
}

/// How many readings the sparklines keep.
pub const HISTORY: usize = 8;

/// What the strip shows, from the samples so far. A figure with no reading is `None`, and a rate needs two.
#[derive(Debug, Default)]
pub struct Meters {
    last: Option<Sample>,
    /// CPU busy as a fraction of all, over the last interval.
    pub cpu: Option<f64>,
    pub mem: Option<(u64, u64)>,
    pub disk: Option<(u64, u64)>,
    /// Bytes a second read and written, received and sent.
    pub io: Option<(f64, f64)>,
    pub net: Option<(f64, f64)>,
    /// The last `HISTORY` fractions of CPU, memory and disk, oldest first.
    pub history: [VecDeque<f64>; 3],
}

/// A counter's growth over `secs`, a second. A counter that went back (an interface that came and went) gives nothing.
fn rate(now: Option<(u64, u64)>, then: Option<(u64, u64)>, secs: f64) -> Option<(f64, f64)> {
    let ((a, b), (c, d)) = (now?, then?);
    (secs > 0.0 && a >= c && b >= d).then(|| ((a - c) as f64 / secs, (b - d) as f64 / secs))
}

/// `used` of `total` as a fraction; nothing when there is no total.
pub fn fraction(pair: Option<(u64, u64)>) -> Option<f64> {
    pair.filter(|(_, t)| *t > 0).map(|(u, t)| (u as f64 / t as f64).clamp(0.0, 1.0))
}

impl Meters {
    pub fn take(&mut self, s: Sample) {
        let then = self.last.take();
        let secs = then.as_ref().map_or(0.0, |t| s.at.saturating_sub(t.at).as_secs_f64());
        let prev = |f: fn(&Sample) -> Option<(u64, u64)>| then.as_ref().and_then(f);
        self.cpu = match (s.cpu, prev(|t| t.cpu)) {
            (Some((busy, all)), Some((b0, a0))) if all > a0 && busy >= b0 => Some(((busy - b0) as f64 / (all - a0) as f64).clamp(0.0, 1.0)),
            _ => None,
        };
        self.io = rate(s.io, prev(|t| t.io), secs);
        self.net = rate(s.net, prev(|t| t.net), secs);
        (self.mem, self.disk) = (s.mem, s.disk);
        for (h, f) in self.history.iter_mut().zip([self.cpu, fraction(s.mem), fraction(s.disk)]) {
            // a reading missed is a gap the line does not invent: it waits for the next
            if let Some(f) = f {
                if h.len() == HISTORY {
                    h.pop_front();
                }
                h.push_back(f);
            }
        }
        self.last = Some(s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(secs: u64, cpu: (u64, u64), io: (u64, u64)) -> Sample {
        Sample { at: Duration::from_secs(secs), cpu: Some(cpu), mem: Some((1, 4)), disk: None, io: Some(io), net: None }
    }

    #[test]
    fn rates_need_two_samples_and_are_per_second() {
        let mut m = Meters::default();

        m.take(at(10, (100, 1000), (0, 0)));
        let first = (m.cpu, m.io);
        m.take(at(12, (150, 1100), (4000, 2000)));

        assert_eq!(first, (None, None));
        assert_eq!(m.cpu, Some(0.5));
        assert_eq!(m.io, Some((2000.0, 1000.0)));
        assert_eq!((m.mem, m.disk, m.net), (Some((1, 4)), None, None));
    }

    #[test]
    fn a_counter_that_went_back_gives_no_rate_and_history_keeps_its_length() {
        let mut m = Meters::default();

        m.take(at(1, (0, 0), (500, 500)));
        m.take(at(2, (10, 10), (100, 600)));
        for s in 3..20 {
            m.take(at(s, (s * 10, s * 10), (0, 0)));
        }

        assert_eq!(m.history[1].len(), HISTORY);
        assert_eq!(m.history[2].len(), 0);
        assert_eq!(rate(Some((100, 600)), Some((500, 500)), 1.0), None);
    }
}
