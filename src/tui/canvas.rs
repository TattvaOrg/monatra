use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Borders, Paragraph};

use crate::layout::find_overlaps;
use crate::model::Output;

pub fn render_canvas(frame: &mut Frame, area: Rect, outputs: &[Output], selected: usize) {
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Layout Canvas ");
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.width < 10 || inner.height < 5 {
        return;
    }

    let enabled: Vec<(usize, &Output)> = outputs
        .iter()
        .enumerate()
        .filter(|(_, o)| o.enabled)
        .collect();

    if enabled.is_empty() {
        let msg = Paragraph::new("No enabled outputs").style(Style::default().fg(Color::Yellow));
        frame.render_widget(msg, inner);
        return;
    }

    let overlaps = find_overlaps(outputs);
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;

    for (_, out) in &enabled {
        let (w, h) = out.effective_logical_size();
        min_x = min_x.min(out.x);
        min_y = min_y.min(out.y);
        max_x = max_x.max(out.x + w as i32);
        max_y = max_y.max(out.y + h as i32);
    }

    let span_x = (max_x - min_x).max(1) as f64;
    let span_y = (max_y - min_y).max(1) as f64;

    let pad_w = inner.width.saturating_sub(2) as f64;
    let pad_h = inner.height.saturating_sub(2) as f64;
    let scale = (pad_w / span_x).min((pad_h * 2.0) / span_y);

    for (idx, out) in enabled {
        let (lw, lh) = out.effective_logical_size();
        let rx = inner.x + 1 + (((out.x - min_x) as f64) * scale).round() as u16;
        let ry = inner.y + 1 + (((out.y - min_y) as f64) * scale * 0.5).round() as u16;
        let rw = ((lw as f64) * scale).round().max(12.0) as u16;
        let rh = ((lh as f64) * scale * 0.5).round().max(4.0) as u16;

        let clamped_w = rw.min(inner.x + inner.width - rx.min(inner.x + inner.width));
        let clamped_h = rh.min(inner.y + inner.height - ry.min(inner.y + inner.height));
        if clamped_w < 4 || clamped_h < 3 {
            continue;
        }

        let is_selected = idx == selected;
        let has_overlap = overlaps.iter().any(|(a, b)| *a == idx || *b == idx);

        let border_color = if has_overlap {
            Color::Red
        } else if is_selected {
            Color::Cyan
        } else {
            Color::Gray
        };

        let title = if is_selected {
            format!(" * {} ", out.name)
        } else {
            format!(" {} ", out.name)
        };

        let box_rect = Rect::new(rx, ry, clamped_w, clamped_h);
        let mon_block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(border_color))
            .title(title);

        let text = format!("{}x{}\n({}, {})", lw, lh, out.x, out.y);
        let style = if is_selected {
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Gray)
        };

        let p = Paragraph::new(text).block(mon_block).style(style);
        frame.render_widget(p, box_rect);
    }
}
