use crate::icons;
use crate::theme::Palette;
use egui::{
    Align, Align2, Area, Button, Color32, CornerRadius, FontId, Frame, Id, Key, Label, Layout,
    Margin, Order, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit,
    UiBuilder, pos2, vec2,
};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileBrowserEntry {
    pub name: String,
    pub rel_path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub kind_tag: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileBrowserAction {
    Navigate(String),
    NavigateUp,
    Refresh,
    RequestImport,
    CreateFolder(String),
    OpenFile(String),
    RenameEntry {
        rel_path: String,
        new_name: String,
    },
    DuplicateEntry(String),
    CopyEntry {
        rel_path: String,
        display_name: String,
        is_dir: bool,
    },
    CutEntry {
        rel_path: String,
        display_name: String,
        is_dir: bool,
    },
    PasteIntoCurrent,
    DeleteEntry(String),
    AssignAsAlbedo(String),
    AssignAsEmission(String),
    SpawnModelInScene(String),
    AssignMeshToSelected(String),
    UnpackArchive(String),
    InspectMetadata(String),
}

#[derive(Clone, Debug)]
pub struct FileContextMenuState {
    pub target_rel_path: String,
    pub target_name: String,
    pub is_dir: bool,
    pub kind_tag: String,
    pub anchor_pos: Pos2,
}

#[derive(Clone, Debug, Default)]
pub struct FileBrowserState {
    pub current_rel: String,
    pub breadcrumbs: Vec<(String, String)>,
    pub entries: Vec<FileBrowserEntry>,
    pub search: String,
    pub selected_rel: Option<String>,
    pub clipboard_label: Option<String>,
    pub clipboard_is_cut: bool,
    pub context_menu: Option<FileContextMenuState>,
    pub press_started_at: Option<(String, f64, Pos2)>,
    pub new_folder_open: bool,
    pub new_folder_name: String,
    pub rename_open: bool,
    pub rename_target_rel: String,
    pub rename_draft: String,
    pub status_toast: Option<(String, f64)>,
}

impl FileBrowserState {
    pub fn set_status_toast(&mut self, message: impl Into<String>, expires_at_secs: f64) {
        self.status_toast = Some((message.into(), expires_at_secs));
    }

    pub fn clear_clipboard(&mut self) {
        self.clipboard_label = None;
        self.clipboard_is_cut = false;
    }

    pub fn close_popups(&mut self) -> bool {
        if self.context_menu.is_some() {
            self.context_menu = None;
            return true;
        }
        if self.rename_open {
            self.rename_open = false;
            self.rename_target_rel.clear();
            self.rename_draft.clear();
            return true;
        }
        if self.new_folder_open {
            self.new_folder_open = false;
            self.new_folder_name.clear();
            return true;
        }
        false
    }
}

pub fn format_file_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn entry_icon_and_color(is_dir: bool, kind_tag: &str) -> (&'static str, Color32) {
    if is_dir || kind_tag == "folder" {
        return (icons::FOLDER, Color32::from_rgb(0xE0, 0xB4, 0x5C));
    }
    match kind_tag {
        "texture" => (icons::IMAGE, Color32::from_rgb(0xA8, 0x8B, 0xF5)),
        "mesh" => (icons::BOX, Color32::from_rgb(0x7C, 0xA8, 0xF0)),
        "script" => (icons::FILE_CODE_2, Color32::from_rgb(0x6E, 0xC8, 0x8E)),
        "scene" => (icons::LAYERS, Color32::from_rgb(0x5E, 0xC2, 0xD6)),
        "audio" => (icons::MUSIC, Color32::from_rgb(0xE8, 0x8B, 0x5A)),
        "material" => (icons::PALETTE, Color32::from_rgb(0x56, 0xC8, 0xC8)),
        "archive" => (icons::ARCHIVE, Color32::from_rgb(0xD8, 0x9B, 0x52)),
        "config" => (icons::SETTINGS, Palette::TEXT_SECONDARY),
        _ => (icons::FILE, Palette::TEXT_MUTED),
    }
}

fn is_archive_entry(kind_tag: &str, name: &str) -> bool {
    if kind_tag == "archive" {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".bbpak") || lower.ends_with(".zip")
}

pub fn render_file_browser(
    ui: &mut egui::Ui,
    state: &mut FileBrowserState,
    has_selected_3d_node: bool,
    long_press_secs: f64,
    actions: &mut Vec<FileBrowserAction>,
) {
    let panel_rect = ui.available_rect_before_wrap();
    let now = ui.input(|i| i.time);
    let primary_down = ui.input(|i| i.pointer.primary_down());
    let pointer_pos = ui.input(|i| i.pointer.interact_pos());

    if !primary_down {
        state.press_started_at = None;
    }

    if let Some((_, expires_at)) = &state.status_toast {
        if now >= *expires_at {
            state.status_toast = None;
        } else {
            ui.ctx().request_repaint_after(Duration::from_millis(120));
        }
    }

    ui.style_mut().interaction.selectable_labels = false;

    render_toolbar(ui, state, actions);
    ui.add_space(4.0);
    render_search_bar(ui, state);

    if state.new_folder_open {
        ui.add_space(4.0);
        render_new_folder_bar(ui, state, actions);
    }

    if state.rename_open {
        ui.add_space(4.0);
        render_rename_bar(ui, state, actions);
    }

    if let Some((toast_msg, _)) = state.status_toast.clone() {
        ui.add_space(4.0);
        Frame::new()
            .fill(Palette::BG_SURFACE)
            .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(7, 3))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(icons::INFO)
                            .size(10.0)
                            .color(Palette::TEXT_SECONDARY),
                    );
                    ui.add(
                        Label::new(
                            RichText::new(toast_msg)
                                .size(9.5)
                                .color(Palette::TEXT_PRIMARY),
                        )
                        .truncate()
                        .selectable(false),
                    );
                });
            });
    }

    ui.add_space(4.0);

    let mut opened_menu_this_frame = false;
    render_entry_list(
        ui,
        state,
        now,
        primary_down,
        pointer_pos,
        long_press_secs.max(0.05),
        &mut opened_menu_this_frame,
        actions,
    );

    if state.context_menu.is_some() {
        render_context_menu(
            ui,
            state,
            has_selected_3d_node,
            opened_menu_this_frame,
            actions,
        );
    }

    if state.clipboard_label.is_some() {
        render_paste_fab(ui, state, panel_rect, actions);
    }
}

fn render_toolbar(
    ui: &mut egui::Ui,
    state: &mut FileBrowserState,
    actions: &mut Vec<FileBrowserAction>,
) {
    let can_up = !state.current_rel.is_empty();
    let total_w = ui.available_width().max(120.0);
    let bar_h = 24.0_f32;
    let (bar_rect, _) = ui.allocate_exact_size(vec2(total_w, bar_h), Sense::hover());

    let right_w = 88.0_f32.min((total_w - 40.0).max(52.0));
    let gap = 4.0_f32;
    let right_rect = Rect::from_min_max(
        pos2((bar_rect.right() - right_w).max(bar_rect.left()), bar_rect.top()),
        bar_rect.max,
    );
    let left_rect = Rect::from_min_max(
        bar_rect.min,
        pos2((right_rect.left() - gap).max(bar_rect.left()), bar_rect.bottom()),
    );

    let up_w = 26.0_f32;
    let up_rect = Rect::from_min_max(
        left_rect.min,
        pos2((left_rect.left() + up_w).min(left_rect.right()), left_rect.bottom()),
    );
    let crumb_rect = Rect::from_min_max(
        pos2((up_rect.right() + gap).min(left_rect.right()), left_rect.top()),
        left_rect.max,
    );

    ui.scope_builder(
        UiBuilder::new()
            .max_rect(up_rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.shrink_clip_rect(up_rect);
            ui.spacing_mut().button_padding = vec2(4.0, 3.0);
            let up_btn = ui.add_enabled(
                can_up,
                Button::new(RichText::new(icons::ARROW_UP).size(11.0).color(if can_up {
                    Palette::TEXT_PRIMARY
                } else {
                    Palette::TEXT_MUTED
                }))
                .fill(Palette::BG_SURFACE)
                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                .corner_radius(CornerRadius::same(4))
                .min_size(vec2(up_w, 22.0)),
            );
            if up_btn.on_hover_text("Up One Level").clicked() {
                state.context_menu = None;
                actions.push(FileBrowserAction::NavigateUp);
            }
        },
    );

    if crumb_rect.width() >= 18.0 {
        ui.painter()
            .rect_filled(crumb_rect, CornerRadius::same(4), Palette::BG_INPUT);
        ui.painter().rect_stroke(
            crumb_rect,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, Palette::BORDER),
            StrokeKind::Inside,
        );
        let crumb_inner = crumb_rect.shrink2(vec2(5.0, 2.0));
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(crumb_inner)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                ui.shrink_clip_rect(crumb_inner);
                ScrollArea::horizontal()
                    .id_salt("bbe_fb_breadcrumbs_scroll")
                    .max_width(crumb_inner.width().max(1.0))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal_centered(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if state.breadcrumbs.is_empty() {
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new("Project")
                                                .size(9.5)
                                                .color(Palette::TEXT_PRIMARY),
                                        )
                                        .frame(false)
                                        .min_size(vec2(0.0, 16.0)),
                                    )
                                    .clicked()
                                {
                                    actions.push(FileBrowserAction::Navigate(String::new()));
                                }
                            } else {
                                let last_idx = state.breadcrumbs.len().saturating_sub(1);
                                let crumbs = state.breadcrumbs.clone();
                                for (idx, (label, rel)) in crumbs.into_iter().enumerate() {
                                    if idx > 0 {
                                        ui.label(
                                            RichText::new(icons::CHEVRON_RIGHT)
                                                .size(8.5)
                                                .color(Palette::TEXT_MUTED),
                                        );
                                    }
                                    let is_last = idx == last_idx;
                                    let seg_color = if is_last {
                                        Palette::TEXT_PRIMARY
                                    } else {
                                        Palette::TEXT_SECONDARY
                                    };
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new(label).size(9.5).color(seg_color),
                                            )
                                            .frame(false)
                                            .min_size(vec2(0.0, 16.0)),
                                        )
                                        .clicked()
                                    {
                                        state.context_menu = None;
                                        actions.push(FileBrowserAction::Navigate(rel));
                                    }
                                }
                            }
                        });
                    });
            },
        );
    }

    ui.scope_builder(
        UiBuilder::new()
            .max_rect(right_rect)
            .layout(Layout::right_to_left(Align::Center)),
        |ui| {
            ui.shrink_clip_rect(right_rect);
            ui.spacing_mut().button_padding = vec2(4.0, 3.0);
            ui.spacing_mut().item_spacing.x = 4.0;

            if ui
                .add(
                    Button::new(
                        RichText::new(icons::REFRESH_CW)
                            .size(10.5)
                            .color(Palette::TEXT_SECONDARY),
                    )
                    .fill(Palette::BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .corner_radius(CornerRadius::same(4))
                    .min_size(vec2(24.0, 22.0)),
                )
                .on_hover_text("Refresh")
                .clicked()
            {
                state.context_menu = None;
                actions.push(FileBrowserAction::Refresh);
            }

            if ui
                .add(
                    Button::new(
                        RichText::new(icons::DOWNLOAD)
                            .size(11.0)
                            .color(Palette::TEXT_PRIMARY),
                    )
                    .fill(Palette::BG_ELEVATED)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                    .corner_radius(CornerRadius::same(4))
                    .min_size(vec2(24.0, 22.0)),
                )
                .on_hover_text("Import Asset")
                .clicked()
            {
                state.context_menu = None;
                actions.push(FileBrowserAction::RequestImport);
            }

            if ui
                .add(
                    Button::new(
                        RichText::new(icons::FOLDER_PLUS)
                            .size(11.0)
                            .color(Palette::TEXT_PRIMARY),
                    )
                    .fill(Palette::BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                    .corner_radius(CornerRadius::same(4))
                    .min_size(vec2(24.0, 22.0)),
                )
                .on_hover_text("New Folder")
                .clicked()
            {
                state.context_menu = None;
                state.rename_open = false;
                state.new_folder_open = !state.new_folder_open;
                state.new_folder_name.clear();
            }
        },
    );
}

fn render_search_bar(ui: &mut egui::Ui, state: &mut FileBrowserState) {
    Frame::new()
        .fill(Palette::BG_INPUT)
        .stroke(Stroke::new(1.0_f32, Palette::BORDER))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(6, 3))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.label(
                    RichText::new(icons::SEARCH)
                        .size(10.0)
                        .color(Palette::TEXT_MUTED),
                );
                let reserve = if state.search.is_empty() { 4.0 } else { 20.0 };
                ui.add(
                    TextEdit::singleline(&mut state.search)
                        .frame(false)
                        .font(FontId::proportional(10.0))
                        .hint_text("Filter files...")
                        .desired_width((ui.available_width() - reserve).max(48.0)),
                );
                if !state.search.is_empty()
                    && ui
                        .add(
                            Button::new(
                                RichText::new(icons::X)
                                    .size(9.5)
                                    .color(Palette::TEXT_MUTED),
                            )
                            .frame(false),
                        )
                        .clicked()
                {
                    state.search.clear();
                }
            });
        });
}

fn render_new_folder_bar(
    ui: &mut egui::Ui,
    state: &mut FileBrowserState,
    actions: &mut Vec<FileBrowserAction>,
) {
    let mut submit = false;
    let mut cancel = false;

    Frame::new()
        .fill(Palette::BG_ELEVATED)
        .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(7, 5))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.label(
                    RichText::new(icons::FOLDER_PLUS)
                        .size(11.0)
                        .color(Color32::from_rgb(0xE0, 0xB4, 0x5C)),
                );
                let edit_w = (ui.available_width() - 78.0).max(60.0);
                let resp = ui.add(
                    TextEdit::singleline(&mut state.new_folder_name)
                        .font(FontId::proportional(10.0))
                        .hint_text("New folder name...")
                        .desired_width(edit_w),
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    submit = true;
                }
                if ui.input(|i| i.key_pressed(Key::Escape)) {
                    cancel = true;
                }
                let valid = !state.new_folder_name.trim().is_empty();
                if ui
                    .add_enabled(
                        valid,
                        Button::new(RichText::new("Create").size(9.5).color(if valid {
                            Palette::TEXT_PRIMARY
                        } else {
                            Palette::TEXT_MUTED
                        }))
                        .fill(Palette::BG_ACTIVE)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                        .corner_radius(CornerRadius::same(4))
                        .min_size(vec2(46.0, 20.0)),
                    )
                    .clicked()
                {
                    submit = true;
                }
                if ui
                    .add(
                        Button::new(
                            RichText::new(icons::X)
                                .size(10.0)
                                .color(Palette::TEXT_MUTED),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    cancel = true;
                }
            });
        });

    if submit {
        let name = state.new_folder_name.trim().to_string();
        if !name.is_empty() {
            actions.push(FileBrowserAction::CreateFolder(name));
            state.new_folder_open = false;
            state.new_folder_name.clear();
        }
    } else if cancel {
        state.new_folder_open = false;
        state.new_folder_name.clear();
    }
}

fn render_rename_bar(
    ui: &mut egui::Ui,
    state: &mut FileBrowserState,
    actions: &mut Vec<FileBrowserAction>,
) {
    let mut submit = false;
    let mut cancel = false;

    Frame::new()
        .fill(Palette::BG_ELEVATED)
        .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(7, 5))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.label(
                    RichText::new(icons::PEN_TOOL)
                        .size(10.5)
                        .color(Palette::TEXT_SECONDARY),
                );
                let edit_w = (ui.available_width() - 78.0).max(60.0);
                let resp = ui.add(
                    TextEdit::singleline(&mut state.rename_draft)
                        .font(FontId::proportional(10.0))
                        .hint_text("Rename...")
                        .desired_width(edit_w),
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    submit = true;
                }
                if ui.input(|i| i.key_pressed(Key::Escape)) {
                    cancel = true;
                }
                let valid = !state.rename_draft.trim().is_empty();
                if ui
                    .add_enabled(
                        valid,
                        Button::new(RichText::new("Rename").size(9.5).color(if valid {
                            Palette::TEXT_PRIMARY
                        } else {
                            Palette::TEXT_MUTED
                        }))
                        .fill(Palette::BG_ACTIVE)
                        .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                        .corner_radius(CornerRadius::same(4))
                        .min_size(vec2(48.0, 20.0)),
                    )
                    .clicked()
                {
                    submit = true;
                }
                if ui
                    .add(
                        Button::new(
                            RichText::new(icons::X)
                                .size(10.0)
                                .color(Palette::TEXT_MUTED),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    cancel = true;
                }
            });
        });

    if submit {
        let new_name = state.rename_draft.trim().to_string();
        if !new_name.is_empty() && !state.rename_target_rel.is_empty() {
            actions.push(FileBrowserAction::RenameEntry {
                rel_path: state.rename_target_rel.clone(),
                new_name,
            });
            state.rename_open = false;
            state.rename_target_rel.clear();
            state.rename_draft.clear();
        }
    } else if cancel {
        state.rename_open = false;
        state.rename_target_rel.clear();
        state.rename_draft.clear();
    }
}

#[allow(clippy::too_many_arguments)]
fn render_entry_list(
    ui: &mut egui::Ui,
    state: &mut FileBrowserState,
    now: f64,
    primary_down: bool,
    pointer_pos: Option<Pos2>,
    long_press_secs: f64,
    opened_menu_this_frame: &mut bool,
    actions: &mut Vec<FileBrowserAction>,
) {
    let query = state.search.trim().to_ascii_lowercase();
    let entries: Vec<FileBrowserEntry> = state
        .entries
        .iter()
        .filter(|e| {
            query.is_empty()
                || e.name.to_ascii_lowercase().contains(&query)
                || e.kind_tag.to_ascii_lowercase().contains(&query)
        })
        .cloned()
        .collect();

    let has_fab = state.clipboard_label.is_some();

    ScrollArea::vertical()
        .id_salt("bbe_fb_entries_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;

            if entries.is_empty() {
                ui.add_space(16.0);
                let msg = if query.is_empty() {
                    "Empty folder"
                } else {
                    "No matching files"
                };
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(msg).size(10.0).color(Palette::TEXT_MUTED));
                });
                return;
            }

            let row_w = ui.available_width().max(80.0);
            let row_h = 28.0_f32;

            for entry in entries {
                let is_selected = state.selected_rel.as_deref() == Some(entry.rel_path.as_str());
                let (row_rect, resp) = ui.allocate_exact_size(vec2(row_w, row_h), Sense::click());

                let mut hold_progress = 0.0_f32;
                let mut long_press_fired = false;

                if primary_down && resp.is_pointer_button_down_on() {
                    let cur_pos = pointer_pos.unwrap_or_else(|| row_rect.center());
                    match &state.press_started_at {
                        Some((rel, start_t, start_pos)) if rel == &entry.rel_path => {
                            if cur_pos.distance(*start_pos) >= 10.0 {
                                state.press_started_at = None;
                            } else {
                                let elapsed = now - *start_t;
                                hold_progress = (elapsed / long_press_secs).clamp(0.0, 1.0) as f32;
                                if elapsed >= long_press_secs {
                                    state.selected_rel = Some(entry.rel_path.clone());
                                    state.context_menu = Some(FileContextMenuState {
                                        target_rel_path: entry.rel_path.clone(),
                                        target_name: entry.name.clone(),
                                        is_dir: entry.is_dir,
                                        kind_tag: entry.kind_tag.to_string(),
                                        anchor_pos: cur_pos,
                                    });
                                    state.press_started_at = None;
                                    long_press_fired = true;
                                    *opened_menu_this_frame = true;
                                } else {
                                    ui.ctx().request_repaint_after(Duration::from_millis(32));
                                }
                            }
                        }
                        None => {
                            state.press_started_at = Some((entry.rel_path.clone(), now, cur_pos));
                            ui.ctx().request_repaint_after(Duration::from_millis(32));
                        }
                        _ => {}
                    }
                }

                if resp.secondary_clicked() {
                    let anchor = pointer_pos.unwrap_or_else(|| row_rect.center());
                    state.selected_rel = Some(entry.rel_path.clone());
                    state.context_menu = Some(FileContextMenuState {
                        target_rel_path: entry.rel_path.clone(),
                        target_name: entry.name.clone(),
                        is_dir: entry.is_dir,
                        kind_tag: entry.kind_tag.to_string(),
                        anchor_pos: anchor,
                    });
                    *opened_menu_this_frame = true;
                } else if !long_press_fired && state.context_menu.is_none() && resp.double_clicked()
                {
                    state.selected_rel = Some(entry.rel_path.clone());
                    if entry.is_dir {
                        actions.push(FileBrowserAction::Navigate(entry.rel_path.clone()));
                    } else if entry.kind_tag == "mesh" {
                        actions.push(FileBrowserAction::SpawnModelInScene(entry.rel_path.clone()));
                    } else {
                        actions.push(FileBrowserAction::OpenFile(entry.rel_path.clone()));
                    }
                } else if !long_press_fired && state.context_menu.is_none() && resp.clicked() {
                    if entry.is_dir {
                        state.selected_rel = Some(entry.rel_path.clone());
                        actions.push(FileBrowserAction::Navigate(entry.rel_path.clone()));
                    } else if is_selected {
                        if entry.kind_tag == "mesh" {
                            actions.push(FileBrowserAction::SpawnModelInScene(
                                entry.rel_path.clone(),
                            ));
                        } else {
                            actions.push(FileBrowserAction::OpenFile(entry.rel_path.clone()));
                        }
                    } else {
                        state.selected_rel = Some(entry.rel_path.clone());
                    }
                }

                let row_fill = if is_selected {
                    Palette::BG_ACTIVE
                } else if resp.hovered() {
                    Palette::BG_SURFACE
                } else {
                    Color32::TRANSPARENT
                };
                if row_fill != Color32::TRANSPARENT {
                    ui.painter()
                        .rect_filled(row_rect, CornerRadius::same(4), row_fill);
                }
                if is_selected {
                    ui.painter().rect_stroke(
                        row_rect,
                        CornerRadius::same(4),
                        Stroke::new(1.0_f32, Palette::BORDER_BRIGHT),
                        StrokeKind::Inside,
                    );
                } else {
                    let sep_y = row_rect.bottom();
                    ui.painter().line_segment(
                        [
                            pos2(row_rect.left() + 6.0, sep_y),
                            pos2(row_rect.right() - 6.0, sep_y),
                        ],
                        Stroke::new(0.5_f32, Palette::ROW_SEP),
                    );
                }

                if hold_progress > 0.15 {
                    let bar_w = row_rect.width() * hold_progress;
                    let bar_rect = Rect::from_min_size(
                        pos2(row_rect.left(), row_rect.bottom() - 2.0),
                        vec2(bar_w, 2.0),
                    );
                    ui.painter()
                        .rect_filled(bar_rect, CornerRadius::same(1), Palette::ACCENT);
                }

                let inner_rect = row_rect.shrink2(vec2(7.0, 2.0));
                ui.scope_builder(UiBuilder::new().max_rect(inner_rect), |ui| {
                    ui.shrink_clip_rect(inner_rect);
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let (icon_glyph, icon_col) =
                            entry_icon_and_color(entry.is_dir, entry.kind_tag);
                        ui.add(
                            Label::new(RichText::new(icon_glyph).size(12.5).color(icon_col))
                                .selectable(false),
                        );

                        let size_text = if entry.is_dir {
                            "DIR".to_string()
                        } else {
                            format_file_size(entry.size_bytes)
                        };
                        let trailing_w = 54.0_f32;
                        let name_w = (inner_rect.width() - trailing_w - 24.0).max(32.0);
                        let name_col = if is_selected || entry.is_dir {
                            Palette::TEXT_PRIMARY
                        } else {
                            Palette::TEXT_SECONDARY
                        };

                        ui.add_sized(
                            vec2(name_w, inner_rect.height()),
                            Label::new(RichText::new(&entry.name).size(10.5).color(name_col))
                                .truncate()
                                .selectable(false),
                        );

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add(
                                Label::new(
                                    RichText::new(size_text)
                                        .size(9.0)
                                        .color(Palette::TEXT_MUTED),
                                )
                                .selectable(false),
                            );
                        });
                    });
                });
            }

            if has_fab {
                ui.add_space(42.0);
            }
        });
}

fn render_context_menu(
    ui: &mut egui::Ui,
    state: &mut FileBrowserState,
    has_selected_3d_node: bool,
    opened_menu_this_frame: bool,
    actions: &mut Vec<FileBrowserAction>,
) {
    let menu = match state.context_menu.clone() {
        Some(m) => m,
        None => return,
    };

    let screen = ui.ctx().screen_rect().shrink(8.0);
    let menu_w = 200.0_f32;
    let est_h = 256.0_f32;
    let clamped_x = menu
        .anchor_pos
        .x
        .clamp(screen.left(), (screen.right() - menu_w).max(screen.left()));
    let clamped_y = menu
        .anchor_pos
        .y
        .clamp(screen.top(), (screen.bottom() - est_h).max(screen.top()));

    let mut close_menu = false;

    let area_resp = Area::new(Id::new("bbe_fb_context_menu"))
        .order(Order::Foreground)
        .fixed_pos(pos2(clamped_x, clamped_y))
        .show(ui.ctx(), |ui| {
            Frame::new()
                .fill(Palette::BG_ELEVATED)
                .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                .corner_radius(CornerRadius::same(7))
                .inner_margin(Margin::same(6))
                .shadow(ui.style().visuals.popup_shadow)
                .show(ui, |ui| {
                    ui.set_width(menu_w);
                    ui.style_mut().interaction.selectable_labels = false;

                    let (hdr_icon, hdr_col) =
                        entry_icon_and_color(menu.is_dir, menu.kind_tag.as_str());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        ui.label(RichText::new(hdr_icon).size(11.0).color(hdr_col));
                        ui.add(
                            Label::new(
                                RichText::new(&menu.target_name)
                                    .size(10.0)
                                    .strong()
                                    .color(Palette::TEXT_PRIMARY),
                            )
                            .truncate()
                            .selectable(false),
                        );
                    });

                    ui.add_space(4.0);
                    let sep_rect = ui.allocate_space(vec2(menu_w, 1.0)).1;
                    ui.painter()
                        .rect_filled(sep_rect, CornerRadius::ZERO, Palette::BORDER);
                    ui.add_space(4.0);

                    ScrollArea::vertical()
                        .id_salt("bbe_fb_context_menu_scroll")
                        .max_height(240.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;

                            if menu.is_dir {
                                if context_menu_item(
                                    ui,
                                    icons::FOLDER_OPEN,
                                    "Open Folder",
                                    Palette::TEXT_PRIMARY,
                                    true,
                                ) {
                                    actions.push(FileBrowserAction::Navigate(
                                        menu.target_rel_path.clone(),
                                    ));
                                    close_menu = true;
                                }
                                if context_menu_item(
                                    ui,
                                    icons::PEN_TOOL,
                                    "Rename",
                                    Palette::TEXT_PRIMARY,
                                    true,
                                ) {
                                    state.new_folder_open = false;
                                    state.rename_open = true;
                                    state.rename_target_rel = menu.target_rel_path.clone();
                                    state.rename_draft = menu.target_name.clone();
                                    close_menu = true;
                                }
                                if context_menu_item(
                                    ui,
                                    icons::CLIPBOARD_COPY,
                                    "Copy",
                                    Palette::TEXT_PRIMARY,
                                    true,
                                ) {
                                    state.clipboard_label = Some(menu.target_name.clone());
                                    state.clipboard_is_cut = false;
                                    actions.push(FileBrowserAction::CopyEntry {
                                        rel_path: menu.target_rel_path.clone(),
                                        display_name: menu.target_name.clone(),
                                        is_dir: true,
                                    });
                                    close_menu = true;
                                }
                                if context_menu_item(
                                    ui,
                                    icons::SCISSORS,
                                    "Cut",
                                    Palette::TEXT_PRIMARY,
                                    true,
                                ) {
                                    state.clipboard_label = Some(menu.target_name.clone());
                                    state.clipboard_is_cut = true;
                                    actions.push(FileBrowserAction::CutEntry {
                                        rel_path: menu.target_rel_path.clone(),
                                        display_name: menu.target_name.clone(),
                                        is_dir: true,
                                    });
                                    close_menu = true;
                                }
                                if context_menu_item(
                                    ui,
                                    icons::COPY,
                                    "Duplicate",
                                    Palette::TEXT_PRIMARY,
                                    true,
                                ) {
                                    actions.push(FileBrowserAction::DuplicateEntry(
                                        menu.target_rel_path.clone(),
                                    ));
                                    close_menu = true;
                                }
                                if context_menu_item(
                                    ui,
                                    icons::FOLDER_PLUS,
                                    "New Subfolder",
                                    Palette::TEXT_PRIMARY,
                                    true,
                                ) {
                                    actions.push(FileBrowserAction::Navigate(
                                        menu.target_rel_path.clone(),
                                    ));
                                    state.rename_open = false;
                                    state.new_folder_open = true;
                                    state.new_folder_name.clear();
                                    close_menu = true;
                                }
                                if context_menu_item(
                                    ui,
                                    icons::TRASH_2,
                                    "Delete",
                                    Palette::DANGER,
                                    true,
                                ) {
                                    actions.push(FileBrowserAction::DeleteEntry(
                                        menu.target_rel_path.clone(),
                                    ));
                                    close_menu = true;
                                }
                            } else {
                                if context_menu_item(
                                    ui,
                                    icons::EXTERNAL_LINK,
                                    "Open",
                                    Palette::TEXT_PRIMARY,
                                    true,
                                ) {
                                    actions.push(FileBrowserAction::OpenFile(
                                        menu.target_rel_path.clone(),
                                    ));
                                    close_menu = true;
                                }
                                if menu.kind_tag == "mesh" {
                                    if context_menu_item(
                                        ui,
                                        icons::BOX,
                                        "Spawn in Scene",
                                        Color32::from_rgb(0x7C, 0xA8, 0xF0),
                                        true,
                                    ) {
                                        actions.push(FileBrowserAction::SpawnModelInScene(
                                            menu.target_rel_path.clone(),
                                        ));
                                        close_menu = true;
                                    }
                                    if context_menu_item(
                                        ui,
                                        icons::CUBOID,
                                        "Assign Mesh to Selected",
                                        Color32::from_rgb(0x7C, 0xA8, 0xF0),
                                        has_selected_3d_node,
                                    ) {
                                        actions.push(FileBrowserAction::AssignMeshToSelected(
                                            menu.target_rel_path.clone(),
                                        ));
                                        close_menu = true;
                                    }
                                }
                                if menu.kind_tag == "texture" && has_selected_3d_node {
                                    if context_menu_item(
                                        ui,
                                        icons::IMAGE,
                                        "Set as Albedo Map",
                                        Color32::from_rgb(0xA8, 0x8B, 0xF5),
                                        true,
                                    ) {
                                        actions.push(FileBrowserAction::AssignAsAlbedo(
                                            menu.target_rel_path.clone(),
                                        ));
                                        close_menu = true;
                                    }
                                    if context_menu_item(
                                        ui,
                                        icons::SPARKLES,
                                        "Set as Emission Map",
                                        Palette::WARNING,
                                        true,
                                    ) {
                                        actions.push(FileBrowserAction::AssignAsEmission(
                                            menu.target_rel_path.clone(),
                                        ));
                                        close_menu = true;
                                    }
                                }
                                if is_archive_entry(menu.kind_tag.as_str(), menu.target_name.as_str()) {
                                    if context_menu_item(
                                        ui,
                                        icons::ARCHIVE_RESTORE,
                                        "Unpack Archive",
                                        Color32::from_rgb(0xD8, 0x9B, 0x52),
                                        true,
                                    ) {
                                        actions.push(FileBrowserAction::UnpackArchive(
                                            menu.target_rel_path.clone(),
                                        ));
                                        close_menu = true;
                                    }
                                }
                                if context_menu_item(
                                    ui,
                                    icons::PEN_TOOL,
                                    "Rename",
                                    Palette::TEXT_PRIMARY,
                                    true,
                                ) {
                                    state.new_folder_open = false;
                                    state.rename_open = true;
                                    state.rename_target_rel = menu.target_rel_path.clone();
                                    state.rename_draft = menu.target_name.clone();
                                    close_menu = true;
                                }
                                if context_menu_item(
                                    ui,
                                    icons::CLIPBOARD_COPY,
                                    "Copy",
                                    Palette::TEXT_PRIMARY,
                                    true,
                                ) {
                                    state.clipboard_label = Some(menu.target_name.clone());
                                    state.clipboard_is_cut = false;
                                    actions.push(FileBrowserAction::CopyEntry {
                                        rel_path: menu.target_rel_path.clone(),
                                        display_name: menu.target_name.clone(),
                                        is_dir: false,
                                    });
                                    close_menu = true;
                                }
                                if context_menu_item(
                                    ui,
                                    icons::SCISSORS,
                                    "Cut",
                                    Palette::TEXT_PRIMARY,
                                    true,
                                ) {
                                    state.clipboard_label = Some(menu.target_name.clone());
                                    state.clipboard_is_cut = true;
                                    actions.push(FileBrowserAction::CutEntry {
                                        rel_path: menu.target_rel_path.clone(),
                                        display_name: menu.target_name.clone(),
                                        is_dir: false,
                                    });
                                    close_menu = true;
                                }
                                if context_menu_item(
                                    ui,
                                    icons::COPY,
                                    "Duplicate",
                                    Palette::TEXT_PRIMARY,
                                    true,
                                ) {
                                    actions.push(FileBrowserAction::DuplicateEntry(
                                        menu.target_rel_path.clone(),
                                    ));
                                    close_menu = true;
                                }
                                if context_menu_item(
                                    ui,
                                    icons::TRASH_2,
                                    "Delete",
                                    Palette::DANGER,
                                    true,
                                ) {
                                    actions.push(FileBrowserAction::DeleteEntry(
                                        menu.target_rel_path.clone(),
                                    ));
                                    close_menu = true;
                                }

                                ui.add_space(3.0);
                                let div_rect =
                                    ui.allocate_space(vec2(ui.available_width(), 1.0)).1;
                                ui.painter()
                                    .rect_filled(div_rect, CornerRadius::ZERO, Palette::BORDER);
                                ui.add_space(3.0);

                                if context_menu_item(
                                    ui,
                                    icons::INFO,
                                    "Inspect Metadata",
                                    Palette::TEXT_PRIMARY,
                                    true,
                                ) {
                                    actions.push(FileBrowserAction::InspectMetadata(
                                        menu.target_rel_path.clone(),
                                    ));
                                    close_menu = true;
                                }
                            }
                        });
                });
        });

    if ui.input(|i| i.key_pressed(Key::Escape)) {
        close_menu = true;
    }

    if !opened_menu_this_frame && !close_menu && ui.input(|i| i.pointer.any_pressed()) {
        if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
            if !area_resp.response.rect.contains(pos) {
                close_menu = true;
            }
        }
    }

    if close_menu {
        state.context_menu = None;
    }
}

fn context_menu_item(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    color: Color32,
    enabled: bool,
) -> bool {
    let text_col = if enabled { color } else { Palette::TEXT_MUTED };
    let resp = ui.add_enabled(
        enabled,
        Button::new(
            RichText::new(format!("{icon}  {label}"))
                .size(10.5)
                .color(text_col),
        )
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(4))
        .min_size(vec2(ui.available_width(), 26.0)),
    );
    resp.clicked()
}

fn render_paste_fab(
    ui: &mut egui::Ui,
    state: &mut FileBrowserState,
    panel_rect: Rect,
    actions: &mut Vec<FileBrowserAction>,
) {
    let label = match &state.clipboard_label {
        Some(l) => l.clone(),
        None => return,
    };
    let screen = ui.ctx().screen_rect().shrink(6.0);
    let anchor_x = (panel_rect.right() - 10.0).clamp(screen.left() + 80.0, screen.right());
    let anchor_y = (panel_rect.bottom() - 10.0).clamp(screen.top() + 36.0, screen.bottom());

    let verb = if state.clipboard_is_cut {
        "Move Here"
    } else {
        "Paste"
    };

    Area::new(Id::new("bbe_fb_paste_fab"))
        .order(Order::Foreground)
        .pivot(Align2::RIGHT_BOTTOM)
        .fixed_pos(pos2(anchor_x, anchor_y))
        .show(ui.ctx(), |ui| {
            Frame::new()
                .fill(Palette::BG_ELEVATED)
                .stroke(Stroke::new(1.0_f32, Palette::BORDER_BRIGHT))
                .corner_radius(CornerRadius::same(16))
                .inner_margin(Margin::symmetric(10, 5))
                .shadow(ui.style().visuals.popup_shadow)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let paste_btn = ui.add(
                            Button::new(
                                RichText::new(format!("{} {verb}", icons::CLIPBOARD_PASTE))
                                    .size(10.5)
                                    .strong()
                                    .color(Palette::TEXT_PRIMARY),
                            )
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE)
                            .min_size(vec2(0.0, 22.0)),
                        );
                        if paste_btn
                            .on_hover_text(format!("{verb}: {label}"))
                            .clicked()
                        {
                            actions.push(FileBrowserAction::PasteIntoCurrent);
                        }

                        if ui
                            .add(
                                Button::new(
                                    RichText::new(icons::X)
                                        .size(10.0)
                                        .color(Palette::TEXT_MUTED),
                                )
                                .fill(Palette::BG_SURFACE)
                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                .corner_radius(CornerRadius::same(10))
                                .min_size(vec2(20.0, 20.0)),
                            )
                            .on_hover_text("Cancel Clipboard")
                            .clicked()
                        {
                            state.clear_clipboard();
                        }
                    });
                });
        });
}
