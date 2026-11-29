//! What is read from this machine: the prover's log through a command, and two files in its directory.

use super::wire;
use crate::monitors::{
    common::{
        local::{file, follow, run_once},
        wire::kept,
    },
    prover::{
        model::{Level, LogEntry, Room, Timing, Unit},
        ports::{Fut, LogFeed, Machine, Notes},
    },
};
use anyhow::{Context, bail};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::sync::mpsc::Receiver;

pub struct CommandLog {
    cmd: Vec<String>,
}

pub fn create_command_log(cmd: &[String]) -> CommandLog {
    CommandLog { cmd: cmd.to_vec() }
}

impl LogFeed for CommandLog {
    fn start(self: Box<Self>) -> Receiver<LogEntry> {
        follow(self.cmd, wire::log_line, |why| LogEntry::plain(Level::Warn, why))
    }
}

pub struct FileNotes {
    dir: PathBuf,
}

pub fn create_file_notes(data_dir: &Path) -> FileNotes {
    FileNotes { dir: data_dir.to_path_buf() }
}

impl FileNotes {
    /// A file that is not there is `None` only while the directory is: without it, nothing can be said to be missing.
    async fn read(&self, name: &str) -> anyhow::Result<Option<Vec<u8>>> {
        let bytes = file(&self.dir.join(name)).await?;
        if bytes.is_none() && tokio::fs::metadata(&self.dir).await.is_err() {
            anyhow::bail!("the prover's directory cannot be read");
        }
        Ok(bytes)
    }
}

/// Only these two files are opened. The pool lease the prover keeps beside them carries a token, and is never read.
impl Notes for FileNotes {
    fn timing(&self) -> Fut<'_, Option<Timing>> {
        Box::pin(async move {
            let Some(bytes) = self.read("timing.json").await? else { return Ok(None) };
            Ok(Some(wire::timing(&serde_json::from_slice(&bytes)?).context("timing.json does not hold the four stages")?))
        })
    }
    fn ceremony_said(&self) -> Fut<'_, Option<String>> {
        Box::pin(async move {
            let Some(bytes) = self.read("ceremony/log").await? else { return Ok(None) };
            let text = String::from_utf8_lossy(&bytes);
            Ok(text.lines().rev().map(str::trim).find(|l| !l.is_empty()).map(|l| kept(l.to_string())))
        })
    }
}

/// The most a run of `unit_cmd` may print, and how long it may take. `systemctl show` prints a few lines at once.
const MAX_UNIT: u64 = 64 << 10;
const UNIT_WAIT: Duration = Duration::from_secs(10);

pub struct LocalMachine {
    unit_cmd: Vec<String>,
    meminfo: PathBuf,
}

pub fn create_local_machine(unit_cmd: &[String]) -> LocalMachine {
    LocalMachine { unit_cmd: unit_cmd.to_vec(), meminfo: "/proc/meminfo".into() }
}

impl Machine for LocalMachine {
    fn unit(&self) -> Fut<'_, Unit> {
        Box::pin(async move {
            let (ok, out) = run_once(&self.unit_cmd, &[], UNIT_WAIT, MAX_UNIT).await?;
            if !ok {
                bail!("unit_cmd failed");
            }
            wire::unit(&out).context("unit_cmd printed no ActiveState")
        })
    }
    /// Linux only: elsewhere the file is not there, the read fails and the page shows a dash.
    fn room(&self) -> Fut<'_, Room> {
        Box::pin(async move {
            let bytes = file(&self.meminfo).await?.context("there is no /proc/meminfo on this machine")?;
            wire::room(&String::from_utf8_lossy(&bytes)).context("/proc/meminfo gives no totals")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[tokio::test]
    async fn the_unit_is_what_the_command_prints_and_a_command_that_fails_or_is_not_set_is_a_failed_read() {
        let cmd = |c: &[&str]| c.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let dir = std::env::temp_dir().join(format!("tacmon-test-prover-room-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a directory");
        std::fs::write(dir.join("meminfo"), "MemTotal: 2048 kB\nMemAvailable: 1024 kB\n").expect("a file");

        let printed = create_local_machine(&cmd(&["printf", "ActiveState=active\\nMemoryCurrent=42\\n"])).unit().await;
        let (failing, unset) = (create_local_machine(&cmd(&["false"])).unit().await, create_local_machine(&[]).unit().await);
        let room = LocalMachine { unit_cmd: Vec::new(), meminfo: dir.join("meminfo") }.room().await;
        let nowhere = LocalMachine { unit_cmd: Vec::new(), meminfo: dir.join("not-there") }.room().await;

        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(printed.ok(), Some(Unit { state: "active".into(), memory: Some(42), ..Default::default() }));
        assert!(failing.is_err() && unset.is_err() && nowhere.is_err());
        assert_eq!(room.ok(), Some(Room { total: 2048 * 1024, available: 1024 * 1024 }));
    }

    #[tokio::test]
    async fn a_prover_that_has_proved_nothing_has_no_times_and_a_missing_directory_is_a_failed_read() {
        let dir = std::env::temp_dir().join(format!("tacmon-test-prover-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("ceremony")).expect("a directory");
        // the lease the prover keeps here: never opened, whatever is in it
        std::fs::write(dir.join("pool-lease.json"), r#"{"id":"p1","lease":"a token"}"#).expect("a file");
        let notes = create_file_notes(&dir);
        let fresh = (notes.timing().await, notes.ceremony_said().await);
        std::fs::write(dir.join("timing.json"), r#"{"core":90.0,"groth16":57.0,"shrink":33.0,"wrap":133.0}"#).expect("a file");
        std::fs::write(dir.join("ceremony/log"), "joining the queue\ncould not join the queue: not now\n\n").expect("a file");

        let read = (notes.timing().await, notes.ceremony_said().await);
        std::fs::write(dir.join("timing.json"), r#"{"core":90.0}"#).expect("a file");
        let part = notes.timing().await;
        let missing = create_file_notes(&dir.join("not-there")).timing().await;

        let _ = std::fs::remove_dir_all(&dir);
        assert!(matches!(fresh, (Ok(None), Ok(None))));
        assert_eq!((read.0.ok(), read.1.ok()), (Some(Some(Timing([90, 33, 133, 57]))), Some(Some("could not join the queue: not now".to_string()))));
        assert!(part.is_err() && missing.is_err());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_link_where_a_file_should_be_is_never_followed() {
        let dir = std::env::temp_dir().join(format!("tacmon-test-prover-link-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a directory");
        std::fs::write(dir.join("pool-lease.json"), r#"{"core":1,"shrink":1,"wrap":1,"groth16":1}"#).expect("a file");
        std::os::unix::fs::symlink(dir.join("pool-lease.json"), dir.join("timing.json")).expect("a link");

        let read = create_file_notes(&dir).timing().await;

        let _ = std::fs::remove_dir_all(&dir);
        assert!(read.is_err());
    }
}
