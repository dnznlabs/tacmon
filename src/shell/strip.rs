//! The line under every monitor's header: this machine's CPU, memory, disk and network, small and dim.

use super::theme::{Icons, Meter, Theme};
use super::widgets::flow;
use crate::host::{HISTORY, Meters, fraction};
use ratatui::{style::Style, text::Line, text::Span};
use std::collections::VecDeque;

/// Cells in a bar.
const BAR: usize = 5;
/// The widest a `size` is, which a rate is padded to so the line holds still as it changes.
const SIZE: usize = 4;
const SPARK: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

/// "9.1G", "340K", "818G": binary units, a decimal only under ten, and never wider than `SIZE`.
fn size(bytes: f64) -> String {
    let units = ["B", "K", "M", "G", "T", "P"];
    let (mut v, mut u) = (bytes.max(0.0), 0);
    // what would round to 1000 goes up a unit, so a figure is never more than four characters
    while v >= 999.5 && u + 1 < units.len() {
        v /= 1024.0;
        u += 1;
    }
    if v < 10.0 && u > 0 { format!("{v:.1}{}", units[u]) } else { format!("{v:.0}{}", units[u]) }
}

/// "20/23G": both in the unit of the whole, so they read against each other.
fn of(used: u64, total: u64) -> String {
    let whole = size(total as f64);
    let unit = whole.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
    let scale = 1024f64.powi(["B", "K", "M", "G", "T", "P"].iter().position(|u| *u == unit).unwrap_or(0) as i32);
    let part = used as f64 / scale;
    format!("{}/{whole}", if part < 10.0 && scale > 1.0 { format!("{part:.1}") } else { format!("{part:.0}") })
}

fn level(f: f64, th: &Theme) -> Style {
    match f {
        f if f >= 0.95 => Style::new().fg(th.bad),
        f if f >= 0.80 => Style::new().fg(th.warn),
        _ => Style::new().fg(th.accent),
    }
}

/// The meter for a fraction now and the ones before it: a short bar, or a sparkline of the last few readings.
fn meter(now: Option<f64>, history: &VecDeque<f64>, th: &Theme) -> Vec<Span<'static>> {
    match th.meter {
        Meter::Spark => {
            let pad = " ".repeat(HISTORY.saturating_sub(history.len()));
            let line: String = history.iter().map(|f| SPARK[(f * (SPARK.len() - 1) as f64).round() as usize]).collect();
            vec![Span::raw(pad), Span::styled(line, now.map_or(th.dim(), |f| level(f, th)))]
        }
        _ => {
            let Some(f) = now else { return vec![Span::styled("▱".repeat(BAR), th.dim())] };
            let full = ((f * BAR as f64).round() as usize).min(BAR);
            vec![Span::styled("▰".repeat(full), level(f, th)), Span::styled("▱".repeat(BAR - full), th.dim())]
        }
    }
}

fn label(plain: &'static str, nerd: &'static str, th: &Theme) -> Span<'static> {
    Span::styled(format!("{} ", if th.icons == Icons::Nerd { nerd } else { plain }), th.dim())
}

fn or_dash(s: Option<String>, width: usize) -> Span<'static> {
    Span::raw(s.unwrap_or_else(|| format!("{:>width$}", "–")))
}

/// One line, at most `width` wide: a group that does not fit is left off whole, never cut.
pub fn line(m: &Meters, width: u16, th: &Theme) -> Line<'static> {
    // padded to the widest a figure gets, a dash too, so the groups after them do not move as the rates change
    let rate = |r: Option<(f64, f64)>, a: &str, b: &str| {
        r.map(|(x, y)| format!("{a}{:>SIZE$}/s {b}{:>SIZE$}/s", size(x), size(y))).unwrap_or_else(|| format!("{a}{:>w$} {b}{:>w$}", "–", "–", w = SIZE + 2))
    };
    let mut cpu = vec![label("cpu", "\u{f0ee0}", th)];
    cpu.extend(meter(m.cpu, &m.history[0], th));
    cpu.push(or_dash(m.cpu.map(|f| format!(" {:>3.0}%", f * 100.0)), 5));
    let mut mem = vec![label("mem", "\u{f035b}", th)];
    mem.extend(meter(fraction(m.mem), &m.history[1], th));
    mem.push(or_dash(m.mem.map(|(u, t)| format!(" {}", of(u, t))), 2));
    let mut disk = vec![label("disk", "\u{f02ca}", th)];
    disk.extend(meter(fraction(m.disk), &m.history[2], th));
    disk.push(or_dash(m.disk.map(|(u, t)| format!(" {}", of(u, t))), 2));
    let io = vec![Span::styled(rate(m.io, "r ", "w "), th.dim())];
    let net = vec![label("net", "\u{f0317}", th), Span::raw(rate(m.net, "↓", "↑"))];
    flow(vec![cpu, mem, disk, io, net], width).into_iter().next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ThemeConfig;
    use crate::host::create_demo_host;

    fn text(l: &Line) -> String {
        l.spans.iter().map(|s| s.content.as_ref()).collect()
    }

    fn meters(samples: usize) -> Meters {
        let (mut host, mut m) = (create_demo_host(), Meters::default());
        for _ in 0..samples {
            m.take(host.sample());
        }
        m
    }

    #[test]
    fn sizes_read_in_binary_units_with_a_decimal_only_under_ten() {
        let figures = [0.0, 900.0, 2048.0 * 1.05, 340.0 * 1024.0, 9.1 * 1024f64.powi(3), 1017.0 * 1024.0, 999.7 * 1024.0];

        let out = figures.map(size);

        assert_eq!(out, ["0B", "900B", "2.1K", "340K", "9.1G", "1.0M", "1.0M"]);
        assert!(out.iter().all(|s| s.chars().count() <= SIZE));
        assert_eq!(of(729 << 30, 818 << 30), "729/818G");
        assert_eq!(of(5 << 29, 23 << 30), "2.5/23G");
    }

    #[test]
    fn a_bar_and_a_sparkline_each_draw_from_the_same_figures() {
        let m = meters(4);
        let (bar, spark) = (Theme::from_config(&ThemeConfig::default()), Theme::from_config(&ThemeConfig { meter: Meter::Spark, ..ThemeConfig::default() }));

        let (b, s) = (text(&line(&m, 200, &bar)), text(&line(&m, 200, &spark)));

        assert!(b.starts_with("cpu ▰▰▱▱▱  39%   mem ▰▰▱▱▱ 15/32G   disk ▰▰▱▱▱ 412/931G   r 2.0M/s w 340K/s   net ↓1.2M/s ↑ 85K/s"), "{b}");
        assert!(s.starts_with("cpu      ▃▄▄  39%   mem     ▄▄▄▄ 15/32G   disk     ▄▄▄▄ 412/931G"), "{s}");
    }

    #[test]
    fn before_a_second_sample_rates_are_dashes_and_a_narrow_line_drops_whole_groups() {
        let (m, th) = (meters(1), Theme::from_config(&ThemeConfig::default()));

        let (first, narrow) = (text(&line(&m, 200, &th)), text(&line(&meters(3), 30, &th)));

        assert!(first.contains("cpu ▱▱▱▱▱    –") && first.contains("r      – w      –") && first.contains("net ↓     – ↑     –"), "{first}");
        assert!(narrow.ends_with("%") && !narrow.contains("mem"), "{narrow}");
    }
}
