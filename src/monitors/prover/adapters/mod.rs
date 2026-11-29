//! The adapters behind the prover monitor's ports, and the one place that chooses between them.

mod http;
mod local;
pub mod memory;
mod wire;

use super::{config::ProverConfig, ports::Ports};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

/// `~/…` under the home directory, as the prover's own default is written. Left as it is where there is no home:
/// the read then fails and shows as failed.
fn at_home(dir: &Path, home: Option<PathBuf>) -> PathBuf {
    match (dir.strip_prefix("~"), home) {
        (Ok(rest), Some(home)) => home.join(rest),
        _ => dir.to_path_buf(),
    }
}

/// The real thing: the prover on this machine, by its API, its log and its directory, and the pool only when one is configured.
pub fn create_ports(cfg: &ProverConfig) -> Ports {
    let dir = at_home(&cfg.data_dir, std::env::var_os("HOME").map(PathBuf::from));
    let client = http::create_http_client();
    Ports {
        prover: Arc::new(http::create_http_prover(client.clone(), &cfg.url)),
        pool: (!cfg.pool_api.is_empty()).then(|| Arc::new(http::create_http_pool(client, &cfg.pool_api)) as _),
        notes: Arc::new(local::create_file_notes(&dir)),
        machine: Arc::new(local::create_local_machine(&cfg.unit_cmd)),
        log: Box::new(local::create_command_log(&cfg.log_cmd)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_pool_is_asked_only_when_one_is_configured() {
        let named = ProverConfig { pool_api: "https://pool.example".into(), ..Default::default() };

        let (unset, set) = (create_ports(&ProverConfig::default()), create_ports(&named));

        assert!(unset.pool.is_none() && set.pool.is_some());
    }

    #[test]
    fn a_directory_under_the_tilde_is_under_home_and_any_other_is_left_alone() {
        let home = || Some(PathBuf::from("/home/op"));

        let out = (at_home(Path::new("~/.tacit-prover"), home()), at_home(Path::new("/srv/prover"), home()), at_home(Path::new("~/.tacit-prover"), None));

        assert_eq!(out, (PathBuf::from("/home/op/.tacit-prover"), PathBuf::from("/srv/prover"), PathBuf::from("~/.tacit-prover")));
    }
}
