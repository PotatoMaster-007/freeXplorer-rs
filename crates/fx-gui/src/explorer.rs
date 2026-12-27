//! The file explorer: the folders of a partition, without mounting it.

use std::collections::BTreeSet;
use std::path::Path;

use eframe::egui::{self, Button, RichText, Sense};
use egui_extras::{Column, TableBuilder};
use fx_core::size;
use fx_core::xbox360::scanner::DetectedPartition;

use crate::app::App;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerRow {
    pub name: String,
    pub is_directory: bool,
    pub size: u64,
    pub modified: String,
}

/// One folder of a partition, as the job that read it sends it back.
#[derive(Debug, Clone)]
pub struct Listing {
    pub path: String,
    pub rows: Vec<ExplorerRow>,
}

/// What was ticked when "Move..." was pressed, waiting for the folder it goes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moving {
    pub from: String,
    pub paths: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Explorer {
    /// The drive it was opened on.
    pub key: String,
    pub part: DetectedPartition,
    /// The folder shown, as a path on the partition: `\` or `\Content\0000`.
    pub path: String,
    pub rows: Vec<ExplorerRow>,
    /// The names of what is ticked, in the folder shown.
    pub chosen: BTreeSet<String>,
    /// Read back what is added and compare it with what it was copied from.
    pub verify: bool,
    /// Write over files that are there already.
    pub replace: bool,
    /// Copy what can be read of a damaged file, with zeros for the rest, instead of stopping.
    pub tolerate: bool,
    pub moving: Option<Moving>,
}

impl Explorer {
    pub fn new(key: String, part: DetectedPartition) -> Explorer {
        Explorer {
            key,
            part,
            path: "\\".into(),
            rows: Vec::new(),
            chosen: BTreeSet::new(),
            verify: true,
            replace: false,
            tolerate: false,
            moving: None,
        }
    }

    /// Starts moving what is ticked: the next step is to open the folder it goes to.
    pub fn start_move(&mut self) {
        if !self.chosen.is_empty() {
            self.moving = Some(Moving {
                from: self.path.clone(),
                paths: self.chosen_paths(),
            });
            self.chosen.clear();
        }
    }

    /// Whether what is being moved can go into the folder shown: not where it already is, and no
    /// folder into itself.
    pub fn can_move_here(&self) -> bool {
        let Some(moving) = &self.moving else { return false };
        let here = self.path.to_lowercase();
        self.path != moving.from
            && !moving.paths.iter().any(|moved| {
                let moved = moved.to_lowercase();
                here == moved || here.starts_with(&format!("{moved}\\"))
            })
    }

    /// Takes what was read. What was ticked stays ticked if the folder is the same one and the
    /// thing is still there.
    pub fn show(&mut self, listing: Listing) {
        if listing.path != self.path {
            self.chosen.clear();
        }
        self.path = listing.path;
        self.rows = listing.rows;
        let there: BTreeSet<&str> = self.rows.iter().map(|r| r.name.as_str()).collect();
        self.chosen.retain(|name| there.contains(name.as_str()));
    }

    pub fn child(&self, name: &str) -> String {
        format!("{}\\{name}", self.path.trim_end_matches('\\'))
    }

    /// The folder this one is in, unless this is the top.
    pub fn parent(&self) -> Option<String> {
        if self.path == "\\" {
            return None;
        }
        let at = self.path.rfind('\\').unwrap_or(0);
        Some(if at == 0 { "\\".into() } else { self.path[..at].into() })
    }

    /// The path of each thing that is ticked.
    pub fn chosen_paths(&self) -> Vec<String> {
        self.chosen.iter().map(|name| self.child(name)).collect()
    }

    pub fn toggle(&mut self, name: &str, on: bool) {
        if on {
            self.chosen.insert(name.to_string());
        } else {
            self.chosen.remove(name);
        }
    }

    pub fn choose_all(&mut self) {
        self.chosen = self.rows.iter().map(|r| r.name.clone()).collect();
    }

    pub fn summary(&self) -> String {
        let bytes: u64 = self
            .rows
            .iter()
            .filter(|r| self.chosen.contains(&r.name) && !r.is_directory)
            .map(|r| r.size)
            .sum();
        let folders = self
            .rows
            .iter()
            .filter(|r| self.chosen.contains(&r.name) && r.is_directory)
            .count();
        let mut text = format!("{} item(s), {} ticked", self.rows.len(), self.chosen.len());
        if bytes > 0 {
            text += &format!(", {} in files", size::format(bytes));
        }
        if folders > 0 {
            text += &format!(", {folders} folder(s) with what is in them");
        }
        text
    }

    /// What is asked before deleting, naming what goes.
    pub fn delete_question(&self) -> String {
        let mut names: Vec<&str> = self.chosen.iter().map(String::as_str).take(8).collect();
        let more = self.chosen.len().saturating_sub(names.len());
        let more = if more > 0 {
            format!("\nand {more} more")
        } else {
            String::new()
        };
        names.sort_unstable();
        format!(
            "Delete these from {}? Folders go with everything in them.\n\n{}{more}",
            self.path,
            names.join("\n")
        )
    }

    /// Where adding and deleting go, said before they happen.
    pub fn effect(changes_file: Option<&Path>, is_image_file: bool) -> String {
        match (changes_file, is_image_file) {
            (Some(file), _) => format!(
                "Try-out mode: what is added or deleted goes to {} and the drive isn't touched.",
                file.display()
            ),
            (None, true) => "Adding and deleting write to the backup file.".into(),
            (None, false) => "Adding and deleting write to the drive.".into(),
        }
    }
}

enum Action {
    None,
    Go(String),
    CopyOut,
    AddFiles,
    AddFolder,
    Delete,
    NewFolder,
    Rename,
    MoveHere,
    Close,
}

pub fn panel(app: &mut App, ui: &mut egui::Ui) {
    let p = app.palette;
    let busy = app.busy();
    let changes = app.mount_choices.changes_path();
    let is_image = app.selected_source().is_some_and(|s| s.disk.is_none());
    let Some(explorer) = app.explorer.as_mut() else {
        return;
    };
    let mut action = Action::None;

    egui::Frame::new()
        .fill(p.card)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.horizontal(|ui| {
                let up = explorer.parent();
                if ui.add_enabled(!busy && up.is_some(), Button::new("Up")).clicked()
                    && let Some(up) = up
                {
                    action = Action::Go(up);
                }
                ui.label(RichText::new(explorer.part.name()).strong().size(15.0));
                ui.add(egui::Label::new(RichText::new(&explorer.path).monospace()).truncate());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add_enabled(!busy, Button::new("Close")).clicked() {
                        action = Action::Close;
                    }
                    if ui.add_enabled(!busy, Button::new("Refresh")).clicked() {
                        action = Action::Go(explorer.path.clone());
                    }
                });
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let some = !explorer.chosen.is_empty();
                if ui
                    .add_enabled(!busy && some, Button::new("Copy to computer..."))
                    .clicked()
                {
                    action = Action::CopyOut;
                }
                if ui.add_enabled(!busy, Button::new("Add files...")).clicked() {
                    action = Action::AddFiles;
                }
                if ui.add_enabled(!busy, Button::new("Add folder...")).clicked() {
                    action = Action::AddFolder;
                }
                if ui.add_enabled(!busy && some, Button::new("Delete...")).clicked() {
                    action = Action::Delete;
                }
                if ui.add_enabled(!busy, Button::new("New folder...")).clicked() {
                    action = Action::NewFolder;
                }
                let one = explorer.chosen.len() == 1;
                if ui.add_enabled(!busy && one, Button::new("Rename...")).clicked() {
                    action = Action::Rename;
                }
                let moving = explorer.moving.is_some();
                if ui
                    .add_enabled(!busy && some && !moving, Button::new("Move..."))
                    .clicked()
                {
                    explorer.start_move();
                }
                ui.add_space(8.0);
                ui.checkbox(&mut explorer.replace, "Replace existing")
                    .on_hover_text("Adding or copying writes over files that are there already");
                ui.checkbox(&mut explorer.verify, "Verify")
                    .on_hover_text("Read back what is added, compare it by SHA-256 and check the volume afterwards");
                ui.checkbox(&mut explorer.tolerate, "Skip unreadable parts")
                    .on_hover_text(
                        "When copying to the computer, what the drive can't read comes out as zeros and is listed in a file, instead of stopping the copy",
                    );
            });
            if let Some(count) = explorer.moving.as_ref().map(|m| m.paths.len()) {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "Moving {count} item(s): open the folder they go to, then press Move here."
                        ))
                        .color(p.note),
                    );
                    if ui
                        .add_enabled(!busy && explorer.can_move_here(), Button::new("Move here"))
                        .clicked()
                    {
                        action = Action::MoveHere;
                    }
                    if ui.add_enabled(!busy, Button::new("Cancel")).clicked() {
                        explorer.moving = None;
                    }
                });
            }
            ui.label(
                RichText::new(Explorer::effect(changes.as_deref(), is_image))
                    .color(if changes.is_some() { p.note } else { p.muted })
                    .size(12.0),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.small_button("Tick all").clicked() {
                    explorer.choose_all();
                }
                if ui.small_button("Untick all").clicked() {
                    explorer.chosen.clear();
                }
                ui.label(RichText::new(explorer.summary()).color(p.muted).size(12.0));
            });
            ui.add_space(4.0);

            let mut ticks = Vec::new();
            TableBuilder::new(ui)
                .striped(true)
                .sense(Sense::hover())
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::exact(28.0))
                .column(Column::remainder().clip(true))
                .column(Column::exact(90.0))
                .column(Column::exact(130.0))
                .header(22.0, |mut header| {
                    for text in ["", "Name", "Size", "Modified"] {
                        header.col(|ui| {
                            ui.label(RichText::new(text).color(p.muted).strong());
                        });
                    }
                })
                .body(|body| {
                    body.rows(24.0, explorer.rows.len(), |mut row| {
                        let entry = &explorer.rows[row.index()];
                        row.col(|ui| {
                            let mut on = explorer.chosen.contains(&entry.name);
                            if ui.checkbox(&mut on, "").changed() {
                                ticks.push((entry.name.clone(), on));
                            }
                        });
                        row.col(|ui| {
                            if entry.is_directory {
                                if ui
                                    .add_enabled(!busy, egui::Link::new(format!("{}\\", entry.name)))
                                    .clicked()
                                {
                                    action = Action::Go(explorer.child(&entry.name));
                                }
                            } else {
                                ui.label(&entry.name);
                            }
                        });
                        row.col(|ui| {
                            if !entry.is_directory {
                                ui.label(size::format(entry.size));
                            }
                        });
                        row.col(|ui| {
                            ui.label(RichText::new(&entry.modified).color(p.muted));
                        });
                    });
                });
            for (name, on) in ticks {
                explorer.toggle(&name, on);
            }
        });

    // the dialogs of the system are opened after the panel, when nothing of the app is borrowed
    match action {
        Action::None => {}
        Action::Go(path) => app.explorer_go(path),
        Action::Close => app.explorer = None,
        Action::Delete => app.explorer_delete(),
        Action::NewFolder => app.explorer_ask_new_folder(),
        Action::Rename => app.explorer_ask_rename(),
        Action::MoveHere => app.explorer_move_here(),
        Action::CopyOut => {
            if let Some(folder) = rfd::FileDialog::new().set_title("Where to copy them").pick_folder() {
                app.explorer_copy_out(folder);
            }
        }
        Action::AddFiles => {
            if let Some(files) = rfd::FileDialog::new()
                .set_title("Files to add to this folder")
                .pick_files()
            {
                app.explorer_add(files);
            }
        }
        Action::AddFolder => {
            if let Some(folder) = rfd::FileDialog::new()
                .set_title("Folder to add to this folder")
                .pick_folder()
            {
                app.explorer_add(vec![folder]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, is_directory: bool, size: u64) -> ExplorerRow {
        ExplorerRow {
            name: name.into(),
            is_directory,
            size,
            modified: String::new(),
        }
    }

    fn a_partition() -> DetectedPartition {
        use fx_core::device::{Device, MemoryDevice};
        use std::sync::Arc;

        let device: Device = Arc::new(MemoryDevice::new(4 << 20));
        fx_core::fatx::format(&device, 0, 4 << 20, &Default::default(), |_| {}).unwrap();
        fx_core::xbox360::scanner::scan(device.as_ref()).unwrap().partitions[0].clone()
    }

    fn explorer() -> Explorer {
        let mut explorer = Explorer::new("k".into(), a_partition());
        explorer.show(Listing {
            path: "\\".into(),
            rows: vec![row("Content", true, 0), row("a.bin", false, 2048)],
        });
        explorer
    }

    #[test]
    fn paths_go_down_and_up() {
        let mut explorer = explorer();
        assert_eq!(explorer.parent(), None);
        assert_eq!(explorer.child("Content"), "\\Content");
        explorer.path = "\\Content".into();
        assert_eq!(explorer.parent().as_deref(), Some("\\"));
        assert_eq!(explorer.child("x"), "\\Content\\x");
        explorer.path = "\\Content\\x".into();
        assert_eq!(explorer.parent().as_deref(), Some("\\Content"));
    }

    #[test]
    fn ticks_stay_while_the_folder_is_the_same_and_the_thing_is_there() {
        let mut explorer = explorer();
        explorer.choose_all();
        assert_eq!(explorer.chosen_paths(), ["\\Content", "\\a.bin"]);
        assert!(explorer.summary().contains("2 ticked, 2 KB"), "{}", explorer.summary());
        assert!(explorer.delete_question().contains("a.bin"));
        explorer.show(Listing {
            path: "\\".into(),
            rows: vec![row("a.bin", false, 2048)],
        });
        assert_eq!(explorer.chosen_paths(), ["\\a.bin"]);
        explorer.show(Listing {
            path: "\\Content".into(),
            rows: vec![row("a.bin", false, 1)],
        });
        assert!(explorer.chosen.is_empty());
    }

    #[test]
    fn a_move_needs_another_folder_that_isnt_inside_what_is_moved() {
        let mut explorer = explorer();
        explorer.toggle("Content", true);
        explorer.start_move();
        assert!(explorer.chosen.is_empty());
        assert!(!explorer.can_move_here(), "it is there already");
        explorer.path = "\\Content".into();
        assert!(!explorer.can_move_here(), "into itself");
        explorer.path = "\\content\\0000".into();
        assert!(!explorer.can_move_here(), "into what is inside it");
        explorer.path = "\\Content2".into();
        assert!(explorer.can_move_here());
    }

    #[test]
    fn what_writing_goes_to_is_said() {
        assert!(Explorer::effect(None, false).contains("to the drive"));
        assert!(Explorer::effect(None, true).contains("backup file"));
        assert!(Explorer::effect(Some(Path::new("/x/try.fxdiff")), false).contains("isn't touched"));
    }
}
