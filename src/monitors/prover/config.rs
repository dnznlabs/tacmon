use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProverConfig {
    /// Off until set: a monitor needs a service of the operator's to watch, and reads nothing before it is asked to.
    pub enabled: bool,
    /// The prover's local HTTP API (`/health`, `/mine`, `/helpdesk`, `/ceremony`). Only ever sent GETs.
    pub url: String,
    /// The prover's own directory (`TACIT_PROVER_DIR`). Two files in it are read, never written: `timing.json` and
    /// `ceremony/log`. Nothing else in it is opened: the pool lease beside them is never read. A leading `~/` is
    /// the home directory.
    pub data_dir: PathBuf,
    /// Command whose stdout is the prover's log, a line each. A line may start with seconds since 1970, as
    /// `journalctl -o short-unix` writes it; one that does not is shown without a time.
    pub log_cmd: Vec<String>,
    /// Command that prints the unit's state, memory and processor time as `Key=Value` lines, as `systemctl show`
    /// does. Run every `refresh.files_secs`. Empty: not run, and the Overview page says nothing of the unit.
    pub unit_cmd: Vec<String>,
    /// The proof pool's API (`https://api.tacit.finance`), for how much work the pool has and how many provers
    /// serve it. Empty: not asked, and this monitor asks nothing outside the machine. Asking sends no address
    /// and nothing else of the operator's.
    pub pool_api: String,
    pub refresh: Refresh,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Refresh {
    pub api_secs: u64,
    pub files_secs: u64,
    /// The pool is never asked more often than every 30 s, whatever this says.
    pub pool_secs: u64,
}

impl Default for ProverConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            url: "http://127.0.0.1:47815".into(),
            data_dir: "~/.tacit-prover".into(),
            log_cmd: ["journalctl", "--user", "-u", "tacit-prover", "-o", "short-unix", "-f", "-n", "2000"].map(String::from).to_vec(),
            unit_cmd: [
                "systemctl",
                "--user",
                "show",
                "tacit-prover",
                "-p",
                "ActiveState",
                "-p",
                "MemoryCurrent",
                "-p",
                "MemoryPeak",
                "-p",
                "CPUUsageNSec",
                "-p",
                "NRestarts",
            ]
            .map(String::from)
            .to_vec(),
            pool_api: String::new(),
            refresh: Refresh::default(),
        }
    }
}

impl Default for Refresh {
    fn default() -> Self {
        Self { api_secs: 2, files_secs: 10, pool_secs: 60 }
    }
}
