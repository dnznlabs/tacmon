//! The prover monitor: the Tacit prover on this machine, watched through its API, its log and two files it keeps.
//! Read only. It sends the prover nothing but GETs, so it can neither ask for a proof nor switch a job on or off.

pub mod adapters;
mod config;
mod feed;
mod model;
mod ports;
mod state;
mod ui;

pub use config::ProverConfig;

use crate::{
    fmt::now,
    shell::{
        monitor::{Monitor, Wake},
        theme::Theme,
    },
};
use feed::Event;
use ports::Ports;
use ratatui::{Frame, crossterm::event::KeyEvent, layout::Rect};
use state::{Page, State};
use tokio::sync::mpsc::Receiver;

pub struct Prover {
    cfg: ProverConfig,
    state: State,
    /// Held until `start` hands them to the feed.
    ports: Option<Ports>,
    events: Option<Receiver<Event>>,
}

pub fn create_prover(cfg: &ProverConfig, demo: bool) -> Prover {
    let ports = if demo { adapters::memory::create_demo_ports(now()) } else { adapters::create_ports(cfg) };
    // a demo shows nothing of the operator's: where their prover answers would otherwise sit in the header
    let cfg = if demo { ProverConfig { enabled: cfg.enabled, refresh: cfg.refresh.clone(), ..Default::default() } } else { cfg.clone() };
    Prover { state: State::new(&cfg, ports.pool.is_some()), cfg, ports: Some(ports), events: None }
}

impl Monitor for Prover {
    fn id(&self) -> &'static str {
        "prover"
    }
    fn subject(&self) -> String {
        self.state.name()
    }
    fn pages(&self) -> &'static [&'static str] {
        &Page::TITLES
    }
    fn page_aliases(&self) -> &'static [(&'static str, usize)] {
        // the first tab's old name, and the name the other monitors' log tab also answers to
        &[("status", Page::Overview as usize), ("activity", Page::Log as usize)]
    }
    fn start(&mut self, wake: Wake) {
        if let Some(ports) = self.ports.take() {
            self.events = Some(feed::start(ports, &self.cfg.refresh, !self.cfg.unit_cmd.is_empty(), wake));
        }
    }
    fn refresh(&mut self, now: u64) {
        self.state.tick(now);
        if let Some(rx) = &mut self.events {
            while let Ok(ev) = rx.try_recv() {
                self.state.apply(ev);
            }
        }
    }
    fn on_key(&mut self, page: usize, key: KeyEvent) {
        self.state.on_key(Page::ALL[page], key);
    }
    fn header_height(&self, width: u16, th: &Theme) -> u16 {
        u16::try_from(ui::header_lines(&self.state, th, width).len()).unwrap_or(u16::MAX)
    }
    fn draw_header(&self, f: &mut Frame, area: Rect, th: &Theme) {
        ui::header(f, area, &self.state, th);
    }
    fn draw_page(&self, f: &mut Frame, area: Rect, page: usize, th: &Theme) {
        ui::page(f, area, Page::ALL[page], &self.state, th);
    }
    fn hints(&self, page: usize) -> &'static str {
        match Page::ALL[page] {
            Page::Proofs | Page::Mining => "↑↓ scroll the proofs",
            Page::Overview => "↑↓ scroll",
            Page::Idle => "read only: the prover's own page switches its jobs",
            Page::Log => "↑↓ scroll · g newest · w warnings only",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_demo_shows_nothing_from_the_operators_config() {
        let cfg = ProverConfig { url: "http://mine.example:9".into(), ..Default::default() };

        let (demo, live) = (create_prover(&cfg, true), create_prover(&cfg, false));

        assert_eq!((demo.subject(), live.subject()), ("127.0.0.1:47815".to_string(), "mine.example:9".to_string()));
    }
}
