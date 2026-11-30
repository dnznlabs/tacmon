use crate::config::ThemeConfig;
use ratatui::style::{Color, Style};
use serde::{Deserialize, Serialize};
use std::str::FromStr;

/// How the machine's strip under the header draws a figure out of its whole.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Meter {
    /// A short bar filled to the figure now.
    #[default]
    Bar,
    /// The last few readings as a sparkline.
    Spark,
    /// No strip: the machine is not read.
    Off,
}

/// What names each figure on the strip.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Icons {
    /// Words: cpu, mem, disk, net.
    #[default]
    Plain,
    /// Nerd Font glyphs, for a terminal whose font has them. Without one they draw as boxes.
    Nerd,
}

pub struct Theme {
    pub accent: Color,
    pub good: Color,
    pub warn: Color,
    pub bad: Color,
    pub dim: Color,
    pub meter: Meter,
    pub icons: Icons,
}

impl Theme {
    /// A colour that does not parse falls back to the default for its role.
    pub fn from_config(c: &ThemeConfig) -> Self {
        let color = |s: &str, d: Color| Color::from_str(s).unwrap_or(d);
        Self {
            accent: color(&c.accent, Color::Cyan),
            good: color(&c.good, Color::Green),
            warn: color(&c.warn, Color::Yellow),
            bad: color(&c.bad, Color::Red),
            dim: color(&c.dim, Color::DarkGray),
            meter: c.meter,
            icons: c.icons,
        }
    }
    pub fn dim(&self) -> Style {
        Style::new().fg(self.dim)
    }
}
