//! Chart Design ▸ Edit Data: a small grid with series across the top and categories down the side.

use egui::Ui;
use serde_json::{Value, json};

use super::{Dialog, buttons};
use crate::SlideApp;
use crate::i18n::Language;

/// What a paste may grow the grid to, header row and category column included.
const MAX_ROWS: usize = 1001;
const MAX_COLUMNS: usize = 65;
const CELL_WIDTH: f32 = 68.0;

type Grid = Vec<Vec<String>>;

fn comma_decimals(language: Language) -> bool {
    use Language::{Ar, En, He, Ja, Ko, ZhHans, ZhHant};
    !matches!(language, En | Ar | He | Ja | Ko | ZhHans | ZhHant)
}

/// A typed or pasted number, with the decimal and grouping marks of `language`.
pub(super) fn parse_number(text: &str, language: Language) -> Option<f64> {
    let s: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let (decimal, group) = if comma_decimals(language) { (',', '.') } else { ('.', ',') };
    // `3.5` typed where the comma is the decimal mark is still three and a half: a grouping
    // mark is always followed by three digits.
    let grouped = s.split(group).skip(1).all(|part| part.chars().take_while(char::is_ascii_digit).count() == 3);
    let plain = if grouped { s.replace(group, "").replace(decimal, ".") } else { s.replace([decimal, group], ".") };
    plain.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn format_number(value: f64, language: Language) -> String {
    let s = value.to_string();
    if comma_decimals(language) { s.replace('.', ",") } else { s }
}

/// Put a tab- or newline-separated block copied from a spreadsheet into the grid at `(row, col)`.
fn paste_block(grid: &mut Grid, row: usize, col: usize, text: &str) {
    let text = text.strip_suffix('\n').unwrap_or(text);
    let block: Vec<Vec<&str>> = text.split('\n').map(|line| line.trim_end_matches('\r').split('\t').collect()).collect();
    let width = grid.first().map_or(0, Vec::len);
    let widest = block.iter().map(Vec::len).max().unwrap_or(0);
    let width = width.max(col.saturating_add(widest)).min(MAX_COLUMNS);
    let height = grid.len().max(row.saturating_add(block.len())).min(MAX_ROWS);
    grid.resize_with(height, Vec::new);
    for r in grid.iter_mut() {
        r.resize(width, String::new());
    }
    for (line, cells) in grid.iter_mut().skip(row).zip(&block) {
        for (cell, value) in line.iter_mut().skip(col).zip(cells) {
            *cell = (*value).to_owned();
        }
    }
}

fn cell_id(row: usize, col: usize) -> egui::Id {
    egui::Id::unique(("chart-data-cell", row, col))
}

/// Take a multi-cell paste aimed at a focused cell before its text box flattens it to one line.
fn take_block_paste(ui: &Ui, grid: &mut Grid) {
    let Some(focused) = ui.memory(|m| m.focused()) else { return };
    let at = grid.iter().enumerate().find_map(|(r, line)| (0..line.len()).find(|&c| cell_id(r, c) == focused).map(|c| (r, c)));
    let Some((row, col)) = at else { return };
    let block = ui.input_mut(|i| {
        let index = i.events.iter().position(|e| matches!(e, egui::Event::Paste(s) if s.contains(['\t', '\n'])))?;
        match i.events.remove(index) {
            egui::Event::Paste(s) => Some(s),
            _ => None,
        }
    });
    if let Some(block) = block {
        paste_block(grid, row, col, &block);
    }
}

pub(super) fn show(app: &mut SlideApp, ui: &mut Ui, d: &mut Dialog) -> bool {
    let ch = app.session.active().and_then(|s| {
        s.selected_shapes().into_iter().find_map(|x| if let lamina_model::ShapeKind::Chart(c) = &x.kind { Some(((**c).clone(), x.id)) } else { None })
    });
    let Some((c, id)) = ch else {
        ui.label(crate::i18n::t("Select a chart first."));
        let (ok, cancel) = buttons(ui, "Close");
        return ok || cancel;
    };
    let language = crate::i18n::current();
    ui.label(crate::i18n::t("Edit the data: first row = series names, first column = categories."));
    let mut grid: Grid = d.params.get("grid").and_then(|g| serde_json::from_value(g.clone()).ok()).unwrap_or_else(|| {
        let mut g = vec![std::iter::once(String::new()).chain(c.series.iter().map(|s| s.name.clone())).collect::<Vec<_>>()];
        for (i, cat) in c.categories.iter().enumerate() {
            let mut row = vec![cat.clone()];
            for s in &c.series {
                row.push(s.values.get(i).copied().flatten().map(|v| format_number(v, language)).unwrap_or_default());
            }
            g.push(row);
        }
        g
    });
    take_block_paste(ui, &mut grid);
    let columns = grid.first().map_or(0, Vec::len);
    let rows = grid.len();
    let (mut drop_row, mut drop_column) = (None, None);
    egui::ScrollArea::both().max_height(320.0).show(ui, |ui| {
        egui::Grid::new("chartdata").striped(true).show(ui, |ui| {
            for (r, row) in grid.iter_mut().enumerate() {
                for (col, cell) in row.iter_mut().enumerate() {
                    let hint = if r + col == 0 { "" } else { crate::i18n::t("Chart cell") };
                    ui.add_sized([CELL_WIDTH, 24.0], egui::TextEdit::singleline(cell).id(cell_id(r, col)).hint_text(hint));
                }
                // The last category stays: a chart needs one.
                if r > 0 && rows > 2 && ui.small_button("×").on_hover_text(crate::i18n::t("Delete")).clicked() {
                    drop_row = Some(r);
                }
                ui.end_row();
            }
            if columns > 2 {
                ui.label("");
                for col in 1..columns {
                    if ui.small_button("×").on_hover_text(crate::i18n::t("Delete")).clicked() {
                        drop_column = Some(col);
                    }
                }
                ui.end_row();
            }
        });
    });
    if let Some(r) = drop_row.filter(|r| *r < grid.len()) {
        grid.remove(r);
    }
    if let Some(col) = drop_column {
        for row in grid.iter_mut().filter(|row| col < row.len()) {
            row.remove(col);
        }
    }
    ui.horizontal(|ui| {
        if ui.button(crate::i18n::t("+ Row")).clicked() && grid.len() < MAX_ROWS {
            grid.push(vec![String::new(); grid.first().map_or(2, Vec::len)]);
        }
        if ui.button(crate::i18n::t("+ Series")).clicked() && columns < MAX_COLUMNS {
            for r in grid.iter_mut() {
                r.push(String::new());
            }
        }
    });
    d.params = json!({"grid": grid});
    let (ok, cancel) = buttons(ui, "OK");
    if ok {
        let names: Vec<String> = grid.first().map(|r| r.iter().skip(1).cloned().collect()).unwrap_or_default();
        let cats: Vec<String> = grid.iter().skip(1).map(|r| r.first().cloned().unwrap_or_default()).collect();
        let series: Vec<Value> = names
            .iter()
            .enumerate()
            .map(|(k, n)| {
                let values: Vec<Option<f64>> = grid.iter().skip(1).map(|r| r.get(k + 1).and_then(|v| parse_number(v, language))).collect();
                json!({"name": n, "values": values})
            })
            .collect();
        let _ = app.run("chart.data", json!({"id": id.0, "categories": cats, "series": series}));
    }
    ok || cancel
}
