//! The Linux adapter: four files under `/proc` and the space on one filesystem. Elsewhere every read is `None`.

use super::{Host, Sample};
use std::path::{Path, PathBuf};
use std::time::Instant;

pub struct ProcHost {
    /// `/proc`, or a directory standing in for it in tests.
    root: PathBuf,
    disk: PathBuf,
    began: Instant,
}

pub fn create_proc_host(disk: &Path) -> ProcHost {
    ProcHost { root: "/proc".into(), disk: disk.to_path_buf(), began: Instant::now() }
}

/// `/proc/stat`'s first line: busy and all ticks. iowait counts as idle; guest time is already inside user.
fn cpu(stat: &str) -> Option<(u64, u64)> {
    let line = stat.lines().find(|l| l.starts_with("cpu "))?;
    let n: Vec<u64> = line.split_whitespace().skip(1).take(8).map(str::parse).collect::<Result<_, _>>().ok()?;
    let all = n.iter().try_fold(0u64, |a, x| a.checked_add(*x))?;
    let idle = n.get(3)? + n.get(4).copied().unwrap_or(0);
    Some((all.checked_sub(idle)?, all))
}

/// `/proc/meminfo`, in kB: in use is all less what is available, as `free` reckons it.
fn mem(meminfo: &str) -> Option<(u64, u64)> {
    let kb = |key: &str| meminfo.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(':')?.split_whitespace().next()?.parse::<u64>().ok());
    let (total, avail) = (kb("MemTotal")?.checked_mul(1024)?, kb("MemAvailable")?.checked_mul(1024)?);
    Some((total.saturating_sub(avail), total))
}

/// Not disks of their own: loop files, memory, network blocks, and device-mapper or RAID layers over disks already counted.
const NOT_DISKS: &[&str] = &["loop", "ram", "zram", "nbd", "sr", "fd", "dm-", "md"];

/// `/proc/diskstats`: bytes read and written over the whole disks. A partition is left out where its disk is
/// listed (`vdb1` under `vdb`, `nvme0n1p1` under `nvme0n1`), so nothing is counted twice. Sectors are 512 bytes
/// here whatever the disk's own size.
fn io(diskstats: &str) -> Option<(u64, u64)> {
    let rows: Vec<(&str, u64, u64)> = diskstats
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            Some((*f.get(2)?, f.get(5)?.parse().ok()?, f.get(9)?.parse().ok()?))
        })
        .collect();
    let names: Vec<&str> = rows.iter().map(|r| r.0).collect();
    let partition = |n: &str| n.ends_with(|c: char| c.is_ascii_digit()) && names.iter().any(|d| *d != n && n.starts_with(d));
    let disks = rows.iter().filter(|(n, ..)| !NOT_DISKS.iter().any(|p| n.starts_with(p)) && !partition(n));
    let mut seen = false;
    let (mut r, mut w) = (0u64, 0u64);
    for (_, sr, sw) in disks {
        seen = true;
        r = r.checked_add(sr.checked_mul(512)?)?;
        w = w.checked_add(sw.checked_mul(512)?)?;
    }
    seen.then_some((r, w))
}

/// `/proc/net/dev`: bytes received and sent over every interface but loopback.
fn net(dev: &str) -> Option<(u64, u64)> {
    let mut seen = false;
    let (mut rx, mut tx) = (0u64, 0u64);
    for (name, rest) in dev.lines().filter_map(|l| l.split_once(':')) {
        let f: Vec<u64> = rest.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        if name.trim() == "lo" || f.len() < 9 {
            continue;
        }
        seen = true;
        (rx, tx) = (rx.checked_add(f[0])?, tx.checked_add(f[8])?);
    }
    seen.then_some((rx, tx))
}

/// In use and in all, as `df` reckons them: in use is what is not free, and all is in use and what is left to an
/// ordinary user, so the blocks kept for root do not read as space.
fn space(path: &Path) -> Option<(u64, u64)> {
    let s = rustix::fs::statvfs(path).ok()?;
    let used = s.f_blocks.checked_sub(s.f_bfree)?.checked_mul(s.f_frsize)?;
    Some((used, used.checked_add(s.f_bavail.checked_mul(s.f_frsize)?)?))
}

impl Host for ProcHost {
    fn sample(&mut self) -> Sample {
        let read = |name: &str| std::fs::read_to_string(self.root.join(name)).ok();
        Sample {
            at: self.began.elapsed(),
            cpu: read("stat").as_deref().and_then(cpu),
            mem: read("meminfo").as_deref().and_then(mem),
            disk: space(&self.disk),
            io: read("diskstats").as_deref().and_then(io),
            net: read("net/dev").as_deref().and_then(net),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DISKSTATS: &str = "\
 254       0 vda 16490908 34116 2113019376 298866 0 0 0 0 0 3837742 298866 0 0 0 0 0 0
 254      16 vdb 308317708 6081545 1000 10424274 22564652 10764667 300 11655737 1 26598735
 254      17 vdb1 308317635 6081545 1000 10424274 22564652 10764667 300 11655737 1 24256249
 259       0 nvme0n1 1 0 10 0 1 0 20 0 0 0
 259       1 nvme0n1p1 1 0 10 0 1 0 20 0 0 0
 253       0 zram0 121864601 0 1743097720 1222686 139631998 0 2024606168 1688771 0 2288478
   7       0 loop0 1 0 99 0 1 0 99 0 0 0
";

    #[test]
    fn whole_disks_are_summed_once_and_layers_over_them_are_left_out() {
        let text = DISKSTATS;

        let got = io(text);

        assert_eq!(got, Some(((2113019376 + 1000 + 10) * 512, (300 + 20) * 512)));
        assert_eq!(io("garbage\n"), None);
    }

    #[test]
    fn cpu_memory_and_network_are_read_from_their_files() {
        let stat = "cpu  100 0 50 800 50 0 0 0 0 0\ncpu0 1 2 3 4 5 6 7 8\n";
        let meminfo = "MemTotal:       24641340 kB\nMemFree:          100 kB\nMemAvailable:    4317560 kB\n";
        let dev = "Inter-|   Receive\n face |bytes\n    lo: 9 1 0 0 0 0 0 0 9 1 0 0 0 0 0 0\n  eth0: 300 2 0 0 0 0 0 0 40 1 0 0 0 0 0 0\n  wg0: 5 1 0 0 0 0 0 0 6 1 0 0 0 0 0 0\n";

        let got = (cpu(stat), mem(meminfo), net(dev));

        assert_eq!(got.0, Some((150, 1000)));
        assert_eq!(got.1, Some(((24641340 - 4317560) * 1024, 24641340 * 1024)));
        assert_eq!(got.2, Some((305, 46)));
        assert_eq!((cpu("cpu  x\n"), mem("MemTotal: 1 kB\n"), net("    lo: 1 1 0 0 0 0 0 0 1 1 0 0 0 0 0 0\n")), (None, None, None));
    }

    #[test]
    fn a_missing_proc_reads_as_nothing_and_space_is_measured_where_asked() {
        let dir = std::env::temp_dir().join(format!("tacmon-host-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a directory");
        let mut host = ProcHost { root: dir.join("not-there"), disk: dir.clone(), began: Instant::now() };

        let s = host.sample();

        assert_eq!((s.cpu, s.mem, s.io, s.net), (None, None, None, None));
        assert!(s.disk.is_some_and(|(used, all)| all > 0 && used <= all), "{:?}", s.disk);
        let _ = std::fs::remove_dir_all(dir);
    }
}
