//! The Linux desktop's global menu: Lámina's menus exported to the top bar through the shared
//! `nodalia-global-menu` crate, so a top bar that shows the focused app's menus (Nodalix's) shows
//! Lámina's. The menus are [`lamina_ui_egui::menus::menu_tree`], the same tree the macOS menu bar
//! and the parity catalogue read; a click runs its command as the ribbon would.
//!
//! With any other registrar, or none, nothing changes in the window: the ribbon is Lámina's
//! in-window menu either way.

use nodalia_global_menu::{Entry, Menu};

/// The exported menu, kept alive with the app: its connection serves the desktop's requests.
pub struct GlobalMenu {
    exporter: nodalia_global_menu::GlobalMenu,
}

impl GlobalMenu {
    /// The commands chosen in the desktop's top bar since the last call.
    pub fn drain(&self) -> Vec<String> {
        self.exporter.take()
    }

    /// Whether the desktop took the menu and shows it in its top bar.
    #[allow(dead_code)]
    pub fn shown(&self) -> bool {
        self.exporter.shown()
    }
}

/// `tree` as the exporter's menus: a command's id is its command name.
fn menus(tree: &[(&str, Vec<(&str, &str)>)]) -> Vec<Menu> {
    tree.iter()
        .map(|(title, items)| {
            let entries =
                items.iter().map(|(label, command)| if *label == "-" { Entry::Separator } else { Entry::action(*command, *label) }).collect();
            Menu::new(*title, entries)
        })
        .collect()
}

/// Export the menus and register them with the desktop's registrar, now and whenever a registrar
/// appears. `None` off Wayland, or without a session bus.
pub fn install(ctx: &egui::Context, wayland: bool) -> Option<GlobalMenu> {
    if !wayland {
        return None;
    }
    let wake = ctx.clone();
    let exporter = nodalia_global_menu::GlobalMenu::start(&menus(&lamina_ui_egui::menus::menu_tree()), move || wake.request_repaint());
    match &exporter {
        Some(_) => log::info!("global menu: exported"),
        None => log::info!("global menu: no session bus"),
    }
    exporter.map(|exporter| GlobalMenu { exporter })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separators_and_commands_map_one_to_one() {
        let tree = vec![("File", vec![("New", "file.new"), ("-", ""), ("Save", "file.save")]), ("Edit", vec![("Undo", "edit.undo")])];
        let out = menus(&tree);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].title, "File");
        assert_eq!(out[0].entries.len(), 3);
        assert_eq!(out[0].entries[1], Entry::Separator);
        assert_eq!(out[0].entries[2], Entry::action("file.save", "Save"));
    }

    #[test]
    fn the_real_menus_export_with_save() {
        let out = menus(&lamina_ui_egui::menus::menu_tree());
        assert!(!out.is_empty());
        let has_save = out.iter().flat_map(|m| &m.entries).any(|e| matches!(e, Entry::Action(a) if a.id == "file.save"));
        assert!(has_save);
    }
}
