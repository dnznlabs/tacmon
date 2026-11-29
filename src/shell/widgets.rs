//! Drawing pieces any monitor's pages can use, so they look like one tool.

use super::theme::Theme;
use ratatui::{
    layout::Constraint,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Cell, Row, Table},
};

/// A status light: a green dot, a red cross, or hollow when the answer is not known. Three shapes, so it reads without colour.
pub fn light(ok: Option<bool>, th: &Theme) -> Span<'static> {
    match ok {
        Some(true) => Span::styled("●", Style::new().fg(th.good)),
        Some(false) => Span::styled("✕", Style::new().fg(th.bad)),
        None => Span::styled("○", th.dim()),
    }
}

pub fn panel(title: String, th: &Theme) -> Block<'static> {
    Block::bordered().border_style(th.dim()).title(title)
}

pub fn table<'a>(title: String, head: &[&'static str], rows: Vec<Row<'a>>, widths: &[Constraint], th: &Theme) -> Table<'a> {
    Table::new(rows, widths.to_vec())
        .header(Row::new(head.iter().map(|h| Cell::from(*h)).collect::<Vec<_>>()).style(th.dim().add_modifier(Modifier::BOLD)))
        .column_spacing(2)
        .block(panel(title, th))
}

/// The rows a table shows after scrolling: never past the last one.
pub fn window<T>(rows: Vec<T>, scroll: usize) -> Vec<T> {
    let skip = scroll.min(rows.len().saturating_sub(1));
    rows.into_iter().skip(skip).collect()
}

/// Fills lines with groups, starting a new line when the next group would not fit. A group is never split: a
/// figure cut off at the edge of the terminal reads as a smaller figure. A group that starts with the divider
/// loses it at the start of a line, where it would separate nothing.
pub fn flow(groups: Vec<Vec<Span<'static>>>, width: u16) -> Vec<Line<'static>> {
    const GAP: &str = "   ";
    const DIVIDER: &str = "│  ";
    let mut lines: Vec<Line> = Vec::new();
    for mut group in groups.into_iter().filter(|g| !g.is_empty()) {
        let wide = Line::from(group.clone()).width();
        match lines.last_mut() {
            Some(line) if line.width() + GAP.len() + wide <= usize::from(width) => {
                line.spans.push(Span::raw(GAP));
                line.spans.extend(group);
            }
            _ => {
                if let Some(first) = group.first_mut()
                    && let Some(rest) = first.content.strip_prefix(DIVIDER)
                {
                    first.content = rest.to_string().into();
                }
                lines.push(Line::from(group));
            }
        }
    }
    lines
}

/// One line of a pane: what it is about, in a column `width` wide, then what is known of it.
pub fn kv(label: &str, width: usize, value: Vec<Span<'static>>, th: &Theme) -> Line<'static> {
    let mut spans = vec![Span::styled(format!(" {label:<width$} "), th.dim())];
    spans.extend(value);
    Line::from(spans)
}

/// A header's group as a line of a pane. A group that opens with a dimmed label and goes on is that label and its
/// figure; any other is a remark with no label. The divider a header puts before a group is dropped.
pub fn fact(mut group: Vec<Span<'static>>, width: usize, th: &Theme) -> Line<'static> {
    let labelled = group.len() > 1 && group[0].style == th.dim();
    let label = if labelled { group.remove(0).content.trim_start_matches("│  ").trim().to_string() } else { String::new() };
    if let Some(first) = group.first_mut()
        && let Some(rest) = first.content.strip_prefix("│  ")
    {
        first.content = rest.to_string().into();
    }
    kv(&label, width, group, th)
}

/// Sections of rows as one text to scroll: each under its title, and the first two beside each other where both
/// fit in `width`, so a wide terminal shows the two directions at once and a narrow one stacks them.
pub fn sections(parts: Vec<(String, Vec<Line<'static>>)>, width: u16, th: &Theme) -> Vec<Line<'static>> {
    const GAP: usize = 4;
    let mut blocks: Vec<Vec<Line>> = parts
        .into_iter()
        .map(|(title, lines)| {
            let mut block = vec![Line::from(Span::styled(format!(" {title}"), Style::new().fg(th.accent).add_modifier(Modifier::BOLD)))];
            block.extend(lines);
            block
        })
        .collect();
    let wide = |block: &[Line]| block.iter().map(Line::width).max().unwrap_or(0);
    let mut out = Vec::new();
    if blocks.len() >= 2 && wide(&blocks[0]) + GAP + wide(&blocks[1]) <= usize::from(width) {
        let (left, right) = (blocks.remove(0), blocks.remove(0));
        // the second column starts half way across where the first leaves it room
        let at = (usize::from(width) / 2).max(wide(&left) + GAP).min(usize::from(width) - wide(&right));
        for i in 0..left.len().max(right.len()) {
            let mut line = left.get(i).cloned().unwrap_or_default();
            if let Some(beside) = right.get(i) {
                line.spans.push(Span::raw(" ".repeat(at.saturating_sub(line.width()))));
                line.spans.extend(beside.spans.iter().cloned());
            }
            out.push(line);
        }
        out.push(Line::default());
    }
    for block in blocks {
        out.extend(block);
        out.push(Line::default());
    }
    out.pop();
    out
}

/// A pane of lines that scrolls: never past the last line, and its title says when there is more than is shown.
pub fn scrolling(f: &mut ratatui::Frame, area: ratatui::layout::Rect, name: &str, lines: Vec<Line<'static>>, scroll: usize, th: &Theme) {
    let shown = usize::from(area.height.saturating_sub(2));
    let from = scroll.min(lines.len().saturating_sub(shown));
    let title = if lines.len() > shown { format!(" {name} · lines {}–{} of {} ", from + 1, from + shown, lines.len()) } else { format!(" {name} ") };
    let pane = ratatui::widgets::Paragraph::new(lines).scroll((u16::try_from(from).unwrap_or(u16::MAX), 0));
    f.render_widget(pane.block(panel(title, th)), area);
}

#[cfg(test)]
mod tests {
    use super::*;

    use ratatui::{Terminal, backend::TestBackend, widgets::Paragraph};

    /// Every page draws text from the board and the log through ratatui. This holds ratatui to what SECURITY.md
    /// claims of it: if a release stops dropping control characters, this fails and not an operator's terminal.
    #[test]
    fn control_characters_in_drawn_text_never_reach_the_terminal() {
        let hostile = "name\x1b[2J\x1b]0;owned\x07 \u{9b}31m bell\x07 back\x08 del\x7f";
        let mut term = Terminal::new(TestBackend::new(80, 3)).expect("a terminal");

        term.draw(|f| f.render_widget(Paragraph::new(hostile), f.area())).expect("a draw");

        let drawn: String = term.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(drawn.contains("name") && drawn.contains("bell"));
        assert!(!drawn.chars().any(char::is_control), "{drawn:?}");
    }

    #[test]
    fn a_group_with_a_label_is_a_row_under_it_and_one_without_is_a_remark() {
        let th = Theme::from_config(&crate::config::ThemeConfig::default());
        let labelled = vec![Span::styled("│  held ", th.dim()), Span::raw("12"), Span::styled("  (log)", th.dim())];
        let remark = vec![Span::styled("(records not read)", th.dim())];

        let lines = [fact(labelled, 6, &th), fact(remark, 6, &th)];

        let text: Vec<String> = lines.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect()).collect();
        assert_eq!(text, [" held   12  (log)", "        (records not read)"]);
    }

    #[test]
    fn two_sections_stand_side_by_side_only_where_both_fit_and_one_under_the_other_where_not() {
        let th = Theme::from_config(&crate::config::ThemeConfig::default());
        let parts = || {
            vec![
                ("One".to_string(), vec![Line::from(" a 1"), Line::from(" b 2")]),
                ("Two".into(), vec![Line::from(" c 3")]),
                ("Three".into(), vec![Line::from(" d 4")]),
            ]
        };
        let text = |ls: Vec<Line>| ls.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>()).collect::<Vec<_>>();

        let (wide, narrow) = (text(sections(parts(), 20, &th)), text(sections(parts(), 9, &th)));

        assert_eq!(wide, [" One       Two", " a 1       c 3", " b 2", "", " Three", " d 4"]);
        assert_eq!(narrow, [" One", " a 1", " b 2", "", " Two", " c 3", "", " Three", " d 4"]);
    }

    #[test]
    fn a_pane_scrolls_no_further_than_its_last_line_and_says_where_it_is() {
        let th = Theme::from_config(&crate::config::ThemeConfig::default());
        let lines = || (1..=6).map(|n| Line::from(format!("line {n}"))).collect::<Vec<_>>();
        let draw = |scroll, height| {
            let mut term = Terminal::new(TestBackend::new(30, height)).expect("a terminal");
            term.draw(|f| scrolling(f, f.area(), "Page", lines(), scroll, &th)).expect("a draw");
            let buf = term.backend().buffer().clone();
            (0..buf.area.height).map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect::<String>()).collect::<Vec<_>>().join("\n")
        };

        let (top, far, whole) = (draw(0, 5), draw(99, 5), draw(0, 8));

        assert!(top.contains("Page · lines 1–3 of 6") && top.contains("line 1") && !top.contains("line 4"), "{top}");
        assert!(far.contains("lines 4–6 of 6") && far.contains("line 6") && !far.contains("line 3"), "{far}");
        assert!(whole.contains(" Page ") && !whole.contains("lines") && whole.contains("line 6"), "{whole}");
    }

    #[test]
    fn a_group_that_does_not_fit_starts_a_line_whole_and_without_its_divider() {
        let groups = || vec![vec![Span::raw("made 12")], vec![Span::raw("│  waiting 3")], vec![]];

        let (wide, narrow) = (flow(groups(), 40), flow(groups(), 12));

        let text = |ls: &[Line]| ls.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>()).collect::<Vec<_>>();
        assert_eq!(text(&wide), ["made 12   │  waiting 3"]);
        assert_eq!(text(&narrow), ["made 12", "waiting 3"]);
    }
}
