use crate::icons;
use crate::theme::{DockMetrics, Palette};
use egui::{
    Align2, Button, Color32, CornerRadius, Event, FontId, Id, Key, LayerId, Order, Pos2, Rect,
    RichText, ScrollArea, Sense, Stroke, StrokeKind, TouchPhase, UiBuilder, pos2,
    scroll_area::ScrollBarVisibility, vec2,
};
use serde::{Deserialize, Serialize};

pub const DRAG_START_DISTANCE: f32 = 10.0;
const TAB_BAR_HEIGHT: f32 = 26.0;
const CANCEL_DROP_RADIUS: f32 = 18.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DockPanelId {
    Explorer,
    Files,
    Properties,
    Terrain,
    Spline,
    World,
    Output,
}

impl DockPanelId {
    pub fn title(self) -> &'static str {
        match self {
            Self::Explorer => "Explorer",
            Self::Files => "Files",
            Self::Properties => "Properties",
            Self::Terrain => "Terrain",
            Self::Spline => "Spline",
            Self::World => "World",
            Self::Output => "Output",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Explorer => icons::LIST_TREE,
            Self::Files => icons::FOLDER,
            Self::Properties => icons::SLIDERS_HORIZONTAL,
            Self::Terrain => icons::MOUNTAIN,
            Self::Spline => icons::ACTIVITY,
            Self::World => icons::GLOBE,
            Self::Output => icons::TERMINAL,
        }
    }

    pub fn default_zone(self) -> DockZone {
        match self {
            Self::Explorer | Self::Files => DockZone::LeftTop,
            Self::Properties | Self::Terrain | Self::Spline | Self::World => DockZone::RightTop,
            Self::Output => DockZone::Bottom,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DockZone {
    LeftTop,
    LeftBottom,
    RightTop,
    RightBottom,
    Bottom,
}

impl DockZone {
    pub fn label(self) -> &'static str {
        match self {
            Self::LeftTop => "Left",
            Self::LeftBottom => "Left Split",
            Self::RightTop => "Right",
            Self::RightBottom => "Right Split",
            Self::Bottom => "Bottom",
        }
    }

    pub fn all() -> [DockZone; 5] {
        [
            Self::LeftTop,
            Self::LeftBottom,
            Self::RightTop,
            Self::RightBottom,
            Self::Bottom,
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DockGroup {
    pub tabs: Vec<DockPanelId>,
    pub active: DockPanelId,
}

impl DockGroup {
    pub fn new(tabs: Vec<DockPanelId>, active: DockPanelId) -> Self {
        let mut group = Self { tabs, active };
        if !group.tabs.contains(&group.active) {
            if let Some(&first) = group.tabs.first() {
                group.active = first;
            } else {
                group.tabs.push(group.active);
            }
        }
        group
    }

    pub fn single(panel: DockPanelId) -> Self {
        Self {
            tabs: vec![panel],
            active: panel,
        }
    }

    pub fn contains(&self, panel: DockPanelId) -> bool {
        self.tabs.contains(&panel)
    }

    pub fn add_tab(&mut self, panel: DockPanelId) {
        if !self.tabs.contains(&panel) {
            self.tabs.push(panel);
        }
        self.active = panel;
    }

    pub fn remove_tab(&mut self, panel: DockPanelId) -> bool {
        self.tabs.retain(|&p| p != panel);
        if self.active == panel {
            if let Some(&first) = self.tabs.first() {
                self.active = first;
            }
        }
        self.tabs.is_empty()
    }

    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DockZoneRects {
    pub left_top: Option<Rect>,
    pub left_bottom: Option<Rect>,
    pub right_top: Option<Rect>,
    pub right_bottom: Option<Rect>,
    pub bottom: Option<Rect>,
    pub viewport: Rect,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DockLayout {
    pub left_top: Option<DockGroup>,
    pub left_bottom: Option<DockGroup>,
    pub right_top: Option<DockGroup>,
    pub right_bottom: Option<DockGroup>,
    pub bottom: Option<DockGroup>,
    pub bottom_expanded: bool,
    pub left_split_ratio: f32,
    pub left_split_ratio_target: f32,
    pub right_split_ratio: f32,
    pub right_split_ratio_target: f32,
    pub left_width: f32,
    pub left_width_target: f32,
    pub right_width: f32,
    pub right_width_target: f32,
    pub bottom_height: f32,
    pub bottom_height_target: f32,
    #[serde(skip)]
    pub drop_preview_alpha: f32,
    #[serde(skip)]
    pub drop_preview_rect: Option<Rect>,
    #[serde(skip)]
    pub dragging_panel: Option<DockPanelId>,
    #[serde(skip)]
    pub drag_origin: Option<Pos2>,
    #[serde(skip)]
    pub hovered_zone: Option<DockZone>,
}

impl Default for DockLayout {
    fn default() -> Self {
        Self {
            left_top: Some(DockGroup::new(
                vec![DockPanelId::Explorer, DockPanelId::Files],
                DockPanelId::Explorer,
            )),
            left_bottom: None,
            right_top: Some(DockGroup::new(
                vec![
                    DockPanelId::Properties,
                    DockPanelId::Terrain,
                    DockPanelId::Spline,
                    DockPanelId::World,
                ],
                DockPanelId::Properties,
            )),
            right_bottom: None,
            bottom: Some(DockGroup::single(DockPanelId::Output)),
            bottom_expanded: false,
            left_split_ratio: 0.5,
            left_split_ratio_target: 0.5,
            right_split_ratio: 0.5,
            right_split_ratio_target: 0.5,
            left_width: DockMetrics::EXPLORER_DEFAULT_W,
            left_width_target: DockMetrics::EXPLORER_DEFAULT_W,
            right_width: DockMetrics::PROPERTIES_DEFAULT_W,
            right_width_target: DockMetrics::PROPERTIES_DEFAULT_W,
            bottom_height: DockMetrics::BOTTOM_DEFAULT_H,
            bottom_height_target: DockMetrics::BOTTOM_DEFAULT_H,
            drop_preview_alpha: 0.0,
            drop_preview_rect: None,
            dragging_panel: None,
            drag_origin: None,
            hovered_zone: None,
        }
    }
}

impl DockLayout {
    pub fn group(&self, zone: DockZone) -> Option<&DockGroup> {
        match zone {
            DockZone::LeftTop => self.left_top.as_ref(),
            DockZone::LeftBottom => self.left_bottom.as_ref(),
            DockZone::RightTop => self.right_top.as_ref(),
            DockZone::RightBottom => self.right_bottom.as_ref(),
            DockZone::Bottom => self.bottom.as_ref(),
        }
    }

    pub fn group_mut(&mut self, zone: DockZone) -> Option<&mut DockGroup> {
        match zone {
            DockZone::LeftTop => self.left_top.as_mut(),
            DockZone::LeftBottom => self.left_bottom.as_mut(),
            DockZone::RightTop => self.right_top.as_mut(),
            DockZone::RightBottom => self.right_bottom.as_mut(),
            DockZone::Bottom => self.bottom.as_mut(),
        }
    }

    pub fn find_panel_zone(&self, panel: DockPanelId) -> Option<DockZone> {
        for zone in DockZone::all() {
            if let Some(group) = self.group(zone) {
                if group.contains(panel) {
                    return Some(zone);
                }
            }
        }
        None
    }

    pub fn has_left(&self) -> bool {
        self.left_top.is_some() || self.left_bottom.is_some()
    }

    pub fn has_left_split(&self) -> bool {
        self.left_top.is_some() && self.left_bottom.is_some()
    }

    pub fn has_right(&self) -> bool {
        self.right_top.is_some() || self.right_bottom.is_some()
    }

    pub fn has_right_split(&self) -> bool {
        self.right_top.is_some() && self.right_bottom.is_some()
    }

    pub fn has_bottom(&self) -> bool {
        self.bottom.is_some() && self.bottom_expanded
    }

    pub fn left_panels(&self) -> Vec<DockPanelId> {
        let mut out = Vec::new();
        if let Some(g) = &self.left_top {
            for &p in &g.tabs {
                if !out.contains(&p) {
                    out.push(p);
                }
            }
        }
        if let Some(g) = &self.left_bottom {
            for &p in &g.tabs {
                if !out.contains(&p) {
                    out.push(p);
                }
            }
        }
        out
    }

    pub fn right_panels(&self) -> Vec<DockPanelId> {
        let mut out = Vec::new();
        if let Some(g) = &self.right_top {
            for &p in &g.tabs {
                if !out.contains(&p) {
                    out.push(p);
                }
            }
        }
        if let Some(g) = &self.right_bottom {
            for &p in &g.tabs {
                if !out.contains(&p) {
                    out.push(p);
                }
            }
        }
        out
    }

    pub fn remove_panel(&mut self, panel: DockPanelId) {
        for zone in DockZone::all() {
            let slot = self.zone_slot_mut(zone);
            if let Some(group) = slot.as_mut() {
                if group.contains(panel) && group.remove_tab(panel) {
                    *slot = None;
                }
            }
        }
        self.normalize_splits();
    }

    pub fn restore_panel(&mut self, panel: DockPanelId) {
        if let Some(zone) = self.find_panel_zone(panel) {
            if let Some(group) = self.group_mut(zone) {
                group.active = panel;
            }
            if zone == DockZone::Bottom {
                self.bottom_expanded = true;
            }
            return;
        }
        let target = panel.default_zone();
        self.move_panel(panel, target);
    }

    pub fn move_panel(&mut self, panel: DockPanelId, target: DockZone) {
        let current = self.find_panel_zone(panel);
        if current == Some(target) {
            if let Some(group) = self.group_mut(target) {
                group.active = panel;
            }
            if target == DockZone::Bottom {
                self.bottom_expanded = true;
            }
            return;
        }

        if let Some(old_zone) = current {
            let old_slot = self.zone_slot_mut(old_zone);
            if let Some(group) = old_slot.as_mut() {
                if group.remove_tab(panel) {
                    *old_slot = None;
                }
            }
        }

        let target_slot = self.zone_slot_mut(target);
        if let Some(group) = target_slot.as_mut() {
            group.add_tab(panel);
        } else {
            *target_slot = Some(DockGroup::single(panel));
        }

        if target == DockZone::Bottom {
            self.bottom_expanded = true;
        }

        if target != DockZone::LeftBottom && self.left_top.is_none() && self.left_bottom.is_some() {
            self.left_top = self.left_bottom.take();
        }
        if target != DockZone::RightBottom
            && self.right_top.is_none()
            && self.right_bottom.is_some()
        {
            self.right_top = self.right_bottom.take();
        }
    }

    pub fn set_left_width_target(&mut self, width: f32) {
        self.left_width_target =
            width.clamp(DockMetrics::EXPLORER_MIN_W, DockMetrics::EXPLORER_MAX_W);
    }

    pub fn set_right_width_target(&mut self, width: f32) {
        self.right_width_target =
            width.clamp(DockMetrics::PROPERTIES_MIN_W, DockMetrics::PROPERTIES_MAX_W);
    }

    pub fn set_bottom_height_target(&mut self, height: f32) {
        self.bottom_height_target = height.clamp(DockMetrics::BOTTOM_MIN_H, 480.0);
    }

    pub fn set_left_split_ratio_target(&mut self, ratio: f32) {
        self.left_split_ratio_target = ratio.clamp(0.2, 0.8);
    }

    pub fn set_right_split_ratio_target(&mut self, ratio: f32) {
        self.right_split_ratio_target = ratio.clamp(0.2, 0.8);
    }

    pub fn tick_animations(&mut self, dt: f32, speed: f32) -> bool {
        let dt = dt.clamp(0.0, 0.1);
        let speed = speed.max(0.0);
        let factor = 1.0 - (-speed * dt).exp();

        let mut animating = false;
        animating |= damp_value(&mut self.left_width, self.left_width_target, factor, 0.05);
        animating |= damp_value(&mut self.right_width, self.right_width_target, factor, 0.05);
        animating |= damp_value(
            &mut self.bottom_height,
            self.bottom_height_target,
            factor,
            0.05,
        );
        animating |= damp_value(
            &mut self.left_split_ratio,
            self.left_split_ratio_target,
            factor,
            0.001,
        );
        animating |= damp_value(
            &mut self.right_split_ratio,
            self.right_split_ratio_target,
            factor,
            0.001,
        );

        let alpha_target = if self.dragging_panel.is_some() && self.hovered_zone.is_some() {
            1.0
        } else {
            0.0
        };
        animating |= damp_value(&mut self.drop_preview_alpha, alpha_target, factor, 0.005);

        if self.drop_preview_alpha == 0.0 && self.dragging_panel.is_none() {
            self.drop_preview_rect = None;
        }

        animating
    }

    pub fn zone_preview_rect(&self, workspace_rect: Rect, zone: DockZone) -> Rect {
        let gap = DockMetrics::GAP;
        let max_side = (workspace_rect.width() * 0.42).max(DockMetrics::EXPLORER_MIN_W);
        let left_w = self
            .left_width
            .clamp(DockMetrics::EXPLORER_MIN_W, max_side)
            .min(workspace_rect.width());
        let right_w = self
            .right_width
            .clamp(DockMetrics::PROPERTIES_MIN_W, max_side)
            .min(workspace_rect.width());
        let bottom_h = self
            .bottom_height
            .clamp(
                DockMetrics::BOTTOM_MIN_H,
                (workspace_rect.height() * DockMetrics::BOTTOM_MAX_FRAC)
                    .max(DockMetrics::BOTTOM_MIN_H),
            )
            .min(workspace_rect.height());

        match zone {
            DockZone::LeftTop => {
                let top_h = (workspace_rect.height() * self.left_split_ratio - gap * 0.5).max(48.0);
                Rect::from_min_size(workspace_rect.min, vec2(left_w, top_h))
            }
            DockZone::LeftBottom => {
                let top_h = (workspace_rect.height() * self.left_split_ratio + gap * 0.5)
                    .min(workspace_rect.height() - 48.0);
                Rect::from_min_max(
                    pos2(workspace_rect.left(), workspace_rect.top() + top_h),
                    pos2(workspace_rect.left() + left_w, workspace_rect.bottom()),
                )
            }
            DockZone::RightTop => {
                let top_h =
                    (workspace_rect.height() * self.right_split_ratio - gap * 0.5).max(48.0);
                Rect::from_min_max(
                    pos2(workspace_rect.right() - right_w, workspace_rect.top()),
                    pos2(workspace_rect.right(), workspace_rect.top() + top_h),
                )
            }
            DockZone::RightBottom => {
                let top_h = (workspace_rect.height() * self.right_split_ratio + gap * 0.5)
                    .min(workspace_rect.height() - 48.0);
                Rect::from_min_max(
                    pos2(
                        workspace_rect.right() - right_w,
                        workspace_rect.top() + top_h,
                    ),
                    workspace_rect.max,
                )
            }
            DockZone::Bottom => {
                let left_inset = if self.has_left() { left_w + gap } else { 0.0 };
                let right_inset = if self.has_right() {
                    right_w + gap
                } else {
                    0.0
                };
                let min_x = workspace_rect.left() + left_inset;
                let max_x = (workspace_rect.right() - right_inset).max(min_x + 80.0);
                Rect::from_min_max(
                    pos2(min_x, workspace_rect.bottom() - bottom_h),
                    pos2(max_x, workspace_rect.bottom()),
                )
            }
        }
    }

    pub fn compute_zone_rects(&self, workspace_rect: Rect) -> DockZoneRects {
        let gap = DockMetrics::GAP;
        let has_left = self.has_left();
        let has_right = self.has_right();
        let has_bottom = self.has_bottom();

        let mut left_w = if has_left {
            self.left_width
                .clamp(DockMetrics::EXPLORER_MIN_W, DockMetrics::EXPLORER_MAX_W)
        } else {
            0.0
        };
        let mut right_w = if has_right {
            self.right_width
                .clamp(DockMetrics::PROPERTIES_MIN_W, DockMetrics::PROPERTIES_MAX_W)
        } else {
            0.0
        };

        let side_gaps = (if has_left { gap } else { 0.0 }) + (if has_right { gap } else { 0.0 });
        let avail_side = (workspace_rect.width() - DockMetrics::VIEWPORT_MIN_W - side_gaps).max(0.0);
        if left_w + right_w > avail_side && left_w + right_w > 0.0 {
            let scale = avail_side / (left_w + right_w);
            left_w *= scale;
            right_w *= scale;
        }

        let (left_top, left_bottom) = if has_left {
            let col = Rect::from_min_size(
                workspace_rect.min,
                vec2(left_w, workspace_rect.height()),
            );
            split_vertical_column(
                col,
                self.left_top.is_some(),
                self.left_bottom.is_some(),
                self.left_split_ratio,
                gap,
            )
        } else {
            (None, None)
        };

        let (right_top, right_bottom) = if has_right {
            let col = Rect::from_min_max(
                pos2(workspace_rect.right() - right_w, workspace_rect.top()),
                workspace_rect.max,
            );
            split_vertical_column(
                col,
                self.right_top.is_some(),
                self.right_bottom.is_some(),
                self.right_split_ratio,
                gap,
            )
        } else {
            (None, None)
        };

        let center_left = workspace_rect.left() + if has_left { left_w + gap } else { 0.0 };
        let center_right =
            (workspace_rect.right() - if has_right { right_w + gap } else { 0.0 }).max(center_left);

        let (viewport, bottom) = if has_bottom {
            let max_bottom = (workspace_rect.height() - DockMetrics::VIEWPORT_MIN_H - gap)
                .min(workspace_rect.height() * DockMetrics::BOTTOM_MAX_FRAC)
                .max(0.0);
            let bh = self
                .bottom_height
                .clamp(DockMetrics::BOTTOM_MIN_H.min(max_bottom), max_bottom);
            let vp = Rect::from_min_max(
                pos2(center_left, workspace_rect.top()),
                pos2(
                    center_right,
                    (workspace_rect.bottom() - bh - gap).max(workspace_rect.top()),
                ),
            );
            let bt = Rect::from_min_max(
                pos2(center_left, workspace_rect.bottom() - bh),
                pos2(center_right, workspace_rect.bottom()),
            );
            (vp, Some(bt))
        } else {
            let vp = Rect::from_min_max(
                pos2(center_left, workspace_rect.top()),
                pos2(center_right, workspace_rect.bottom()),
            );
            (vp, None)
        };

        DockZoneRects {
            left_top,
            left_bottom,
            right_top,
            right_bottom,
            bottom,
            viewport,
        }
    }

    fn zone_slot_mut(&mut self, zone: DockZone) -> &mut Option<DockGroup> {
        match zone {
            DockZone::LeftTop => &mut self.left_top,
            DockZone::LeftBottom => &mut self.left_bottom,
            DockZone::RightTop => &mut self.right_top,
            DockZone::RightBottom => &mut self.right_bottom,
            DockZone::Bottom => &mut self.bottom,
        }
    }

    fn normalize_splits(&mut self) {
        if self.left_top.is_none() && self.left_bottom.is_some() {
            self.left_top = self.left_bottom.take();
        }
        if self.right_top.is_none() && self.right_bottom.is_some() {
            self.right_top = self.right_bottom.take();
        }
    }
}

pub fn hit_test_zone(workspace_rect: Rect, pointer: Pos2) -> DockZone {
    let w = workspace_rect.width().max(1.0);
    let h = workspace_rect.height().max(1.0);
    let nx = ((pointer.x - workspace_rect.left()) / w).clamp(0.0, 1.0);
    let ny = ((pointer.y - workspace_rect.top()) / h).clamp(0.0, 1.0);

    if nx < 0.30 {
        if ny < 0.50 {
            DockZone::LeftTop
        } else {
            DockZone::LeftBottom
        }
    } else if nx > 0.70 {
        if ny < 0.50 {
            DockZone::RightTop
        } else {
            DockZone::RightBottom
        }
    } else if ny > 0.65 {
        DockZone::Bottom
    } else if nx < 0.50 {
        if ny < 0.50 {
            DockZone::LeftTop
        } else {
            DockZone::LeftBottom
        }
    } else if ny < 0.50 {
        DockZone::RightTop
    } else {
        DockZone::RightBottom
    }
}

pub fn render_tab_bar(
    ui: &mut egui::Ui,
    group: &mut DockGroup,
    dragging: &mut Option<DockPanelId>,
    drag_origin: &mut Option<Pos2>,
    close_clicked: &mut Option<DockPanelId>,
) {
    let tabs = group.tabs.clone();
    let full_rect = ui.max_rect();
    let bar_h = TAB_BAR_HEIGHT;
    let bar_rect = Rect::from_min_size(full_rect.min, vec2(full_rect.width().max(40.0), bar_h));
    let close_w = 24.0_f32;
    let tabs_rect = Rect::from_min_max(
        bar_rect.min,
        pos2((bar_rect.right() - close_w).max(bar_rect.left() + 16.0), bar_rect.bottom()),
    );
    let close_rect = Rect::from_min_max(
        pos2(tabs_rect.right(), bar_rect.top()),
        bar_rect.max,
    );

    let compact = tabs.len() >= 3 || tabs_rect.width() < 165.0;
    let font_size = if compact { 9.5 } else { 10.5 };
    let pad_x = if compact { 10.0 } else { 16.0 };

    ui.scope_builder(UiBuilder::new().max_rect(tabs_rect), |ui| {
        ui.shrink_clip_rect(tabs_rect);
        ScrollArea::horizontal()
            .id_salt(("bbe_dock_tab_scroll", &tabs))
            .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.set_min_height(bar_h - 2.0);
                    ui.spacing_mut().item_spacing.x = 3.0;

                    for &panel in &tabs {
                        let active = group.active == panel;
                        let is_being_dragged = *dragging == Some(panel);

                        let icon_only = tabs.len() >= 3;
                        let label_text = if icon_only {
                            panel.icon().to_string()
                        } else {
                            format!("{} {}", panel.icon(), panel.title())
                        };
                        let font_id = FontId::proportional(if icon_only { 12.5 } else { font_size });
                        let galley = ui.painter().layout_no_wrap(
                            label_text.clone(),
                            font_id.clone(),
                            if active {
                                Palette::TEXT_PRIMARY
                            } else {
                                Palette::TEXT_MUTED
                            },
                        );
                        let tab_w = if icon_only { 26.0 } else { galley.size().x + pad_x };
                        let (rect, resp) =
                            ui.allocate_exact_size(vec2(tab_w, 22.0), Sense::click_and_drag());

                        let fill = if is_being_dragged {
                            Palette::BG_ELEVATED
                        } else if active {
                            Palette::BG_ACTIVE
                        } else if resp.hovered() {
                            Palette::BG_HOVER
                        } else {
                            Color32::TRANSPARENT
                        };
                        let stroke = if active || is_being_dragged {
                            Stroke::new(1.0_f32, Palette::BORDER_BRIGHT)
                        } else {
                            Stroke::NONE
                        };

                        ui.painter().rect(
                            rect,
                            CornerRadius::same(5),
                            fill,
                            stroke,
                            StrokeKind::Inside,
                        );

                        if active {
                            let indicator = Rect::from_min_max(
                                pos2(rect.left() + 6.0, rect.bottom() - 2.0),
                                pos2(rect.right() - 6.0, rect.bottom()),
                            );
                            ui.painter()
                                .rect_filled(indicator, CornerRadius::same(1), Palette::ACCENT);
                        }

                        let text_color = if active || resp.hovered() {
                            Palette::TEXT_PRIMARY
                        } else {
                            Palette::TEXT_MUTED
                        };
                        ui.painter().text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            label_text,
                            font_id,
                            text_color,
                        );

                        if resp.clicked() {
                            group.active = panel;
                        }

                        if resp.drag_started() {
                            *drag_origin = ui.ctx().input(|i| i.pointer.interact_pos());
                        }

                        if resp.dragged() {
                            if let Some(pointer_pos) = ui.ctx().input(|i| i.pointer.interact_pos()) {
                                let origin = *drag_origin.get_or_insert(pointer_pos);
                                if pointer_pos.distance(origin) > DRAG_START_DISTANCE {
                                    *dragging = Some(panel);
                                    group.active = panel;
                                }
                            }
                        }
                    }
                });
            });
    });

    ui.scope_builder(UiBuilder::new().max_rect(close_rect), |ui| {
        ui.shrink_clip_rect(close_rect);
        ui.centered_and_justified(|ui| {
            let close_btn = ui
                .add(
                    Button::new(
                        RichText::new(icons::X)
                            .size(10.5)
                            .color(Palette::TEXT_MUTED),
                    )
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(4))
                    .min_size(vec2(20.0, 20.0)),
                )
                .on_hover_text("Close Panel");
            if close_btn.clicked() {
                *close_clicked = Some(group.active);
            }
        });
    });

    let sep_y = bar_rect.bottom() + 1.0;
    ui.painter().line_segment(
        [pos2(bar_rect.left(), sep_y), pos2(bar_rect.right(), sep_y)],
        Stroke::new(1.0_f32, Palette::ROW_SEP),
    );
}

pub fn render_drop_overlay(ctx: &egui::Context, workspace_rect: Rect, layout: &mut DockLayout) {
    let dt = ctx.input(|i| i.stable_dt).clamp(0.0, 0.1);
    let rect_factor = 1.0 - (-18.0_f32 * dt).exp();

    if let Some(panel) = layout.dragging_panel {
        let (esc_pressed, touch_cancelled, any_released, any_down, pointer) = ctx.input(|i| {
            let cancelled = i.events.iter().any(|e| {
                matches!(
                    e,
                    Event::Touch {
                        phase: TouchPhase::Cancel,
                        ..
                    }
                )
            });
            (
                i.key_pressed(Key::Escape),
                cancelled,
                i.pointer.any_released(),
                i.pointer.any_down(),
                i.pointer.hover_pos().or(i.pointer.interact_pos()),
            )
        });

        if esc_pressed || touch_cancelled {
            layout.dragging_panel = None;
            layout.drag_origin = None;
            layout.hovered_zone = None;
            ctx.request_repaint();
            return;
        }

        let in_cancel_zone = pointer.is_none_or(|pos| {
            !workspace_rect.contains(pos)
                || layout
                    .drag_origin
                    .is_some_and(|origin| pos.distance(origin) <= CANCEL_DROP_RADIUS)
        });

        if let Some(pos) = pointer {
            if in_cancel_zone {
                layout.hovered_zone = None;
            } else {
                let zone = hit_test_zone(workspace_rect, pos);
                layout.hovered_zone = Some(zone);
                let target_rect = layout.zone_preview_rect(workspace_rect, zone);
                layout.drop_preview_rect = Some(match layout.drop_preview_rect {
                    Some(current) => lerp_rect(current, target_rect, rect_factor.max(0.2)),
                    None => target_rect,
                });
            }
        }

        let painter = ctx.layer_painter(LayerId::new(
            Order::Foreground,
            Id::new("bbe_dock_drop_overlay"),
        ));

        let alpha = layout.drop_preview_alpha.clamp(0.25, 1.0);
        if let (Some(preview_rect), Some(zone)) = (layout.drop_preview_rect, layout.hovered_zone) {
            paint_drop_preview(&painter, preview_rect, panel, zone, alpha);
        }

        if let Some(pos) = pointer {
            let ghost_text = if in_cancel_zone {
                format!("{} {} (Cancel)", panel.icon(), panel.title())
            } else {
                format!("{} {}", panel.icon(), panel.title())
            };
            let font_id = FontId::proportional(11.0);
            let galley =
                painter.layout_no_wrap(ghost_text.clone(), font_id.clone(), Palette::TEXT_PRIMARY);
            let ghost_size = galley.size() + vec2(18.0, 10.0);
            let ghost_rect =
                Rect::from_min_size(pos + vec2(12.0, -ghost_size.y * 0.5), ghost_size);
            painter.rect(
                ghost_rect,
                CornerRadius::same(6),
                Color32::from_rgba_unmultiplied(0x16, 0x18, 0x1F, 235),
                Stroke::new(1.0_f32, Palette::BORDER_BRIGHT),
                StrokeKind::Inside,
            );
            painter.text(
                ghost_rect.center(),
                Align2::CENTER_CENTER,
                ghost_text,
                font_id,
                if in_cancel_zone {
                    Palette::TEXT_MUTED
                } else {
                    Palette::TEXT_PRIMARY
                },
            );
        }

        if any_released {
            if let Some(target_zone) = layout.hovered_zone {
                layout.move_panel(panel, target_zone);
            }
            layout.dragging_panel = None;
            layout.drag_origin = None;
            layout.hovered_zone = None;
        } else if !any_down {
            layout.dragging_panel = None;
            layout.drag_origin = None;
            layout.hovered_zone = None;
        }
        ctx.request_repaint();
    } else if layout.drop_preview_alpha > 0.01 {
        if let Some(preview_rect) = layout.drop_preview_rect {
            let painter = ctx.layer_painter(LayerId::new(
                Order::Foreground,
                Id::new("bbe_dock_drop_overlay"),
            ));
            let alpha = layout.drop_preview_alpha.clamp(0.0, 1.0);
            painter.rect(
                preview_rect,
                CornerRadius::same(7),
                Color32::from_rgba_unmultiplied(0xEC, 0xEE, 0xF2, (34.0 * alpha) as u8),
                Stroke::new(
                    1.5_f32,
                    Color32::from_rgba_unmultiplied(0xEC, 0xEE, 0xF2, (170.0 * alpha) as u8),
                ),
                StrokeKind::Inside,
            );
            ctx.request_repaint();
        }
    }
}

fn paint_drop_preview(
    painter: &egui::Painter,
    rect: Rect,
    panel: DockPanelId,
    zone: DockZone,
    alpha: f32,
) {
    let fill = Color32::from_rgba_unmultiplied(0xEC, 0xEE, 0xF2, (34.0 * alpha) as u8);
    let border = Color32::from_rgba_unmultiplied(0xEC, 0xEE, 0xF2, (185.0 * alpha) as u8);
    painter.rect(
        rect,
        CornerRadius::same(7),
        fill,
        Stroke::new(1.5_f32, border),
        StrokeKind::Inside,
    );

    let badge_text = format!("{}  {} -> {}", panel.icon(), panel.title(), zone.label());
    let font_id = FontId::proportional(11.0);
    let galley = painter.layout_no_wrap(badge_text.clone(), font_id.clone(), Palette::TEXT_PRIMARY);
    let badge_size = galley.size() + vec2(18.0, 10.0);
    let badge_rect = Rect::from_center_size(rect.center(), badge_size);
    painter.rect(
        badge_rect,
        CornerRadius::same(6),
        Color32::from_rgba_unmultiplied(0x10, 0x11, 0x15, (230.0 * alpha) as u8),
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(0x32, 0x36, 0x42, (240.0 * alpha) as u8),
        ),
        StrokeKind::Inside,
    );
    painter.text(
        badge_rect.center(),
        Align2::CENTER_CENTER,
        badge_text,
        font_id,
        Color32::from_rgba_unmultiplied(0xEC, 0xEE, 0xF2, (255.0 * alpha) as u8),
    );
}

fn split_vertical_column(
    col: Rect,
    has_top: bool,
    has_bottom: bool,
    ratio: f32,
    gap: f32,
) -> (Option<Rect>, Option<Rect>) {
    match (has_top, has_bottom) {
        (true, false) => (Some(col), None),
        (false, true) => (None, Some(col)),
        (true, true) => {
            let ratio = ratio.clamp(0.2, 0.8);
            let top_h = ((col.height() - gap) * ratio).max(40.0);
            let top = Rect::from_min_size(col.min, vec2(col.width(), top_h));
            let bottom_y = (top.bottom() + gap).min(col.bottom());
            let bottom = Rect::from_min_max(pos2(col.left(), bottom_y), col.max);
            (Some(top), Some(bottom))
        }
        (false, false) => (None, None),
    }
}

fn damp_value(current: &mut f32, target: f32, factor: f32, eps: f32) -> bool {
    let diff = target - *current;
    if diff.abs() <= eps {
        *current = target;
        false
    } else {
        *current += diff * factor;
        if (target - *current).abs() <= eps {
            *current = target;
            false
        } else {
            true
        }
    }
}

fn lerp_rect(a: Rect, b: Rect, t: f32) -> Rect {
    let t = t.clamp(0.0, 1.0);
    Rect::from_min_max(
        pos2(
            a.min.x + (b.min.x - a.min.x) * t,
            a.min.y + (b.min.y - a.min.y) * t,
        ),
        pos2(
            a.max.x + (b.max.x - a.max.x) * t,
            a.max.y + (b.max.y - a.max.y) * t,
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_layout_tabs_explorer_and_files_on_left_top() {
        let layout = DockLayout::default();
        let left_top = layout.left_top.as_ref().expect("left_top must exist");
        assert_eq!(left_top.tabs, vec![DockPanelId::Explorer, DockPanelId::Files]);
        assert_eq!(left_top.active, DockPanelId::Explorer);
        assert!(layout.left_bottom.is_none());

        let right_top = layout.right_top.as_ref().expect("right_top must exist");
        assert_eq!(
            right_top.tabs,
            vec![
                DockPanelId::Properties,
                DockPanelId::Terrain,
                DockPanelId::Spline,
                DockPanelId::World,
            ]
        );
        assert_eq!(right_top.active, DockPanelId::Properties);
        assert!(layout.right_bottom.is_none());

        let bottom = layout.bottom.as_ref().expect("bottom must exist");
        assert_eq!(bottom.tabs, vec![DockPanelId::Output]);
        assert_eq!(bottom.active, DockPanelId::Output);
        assert!(!layout.bottom_expanded);
    }

    #[test]
    fn move_files_to_left_bottom_creates_same_side_split() {
        let mut layout = DockLayout::default();
        layout.move_panel(DockPanelId::Files, DockZone::LeftBottom);

        let left_top = layout.left_top.as_ref().expect("left_top remains");
        assert_eq!(left_top.tabs, vec![DockPanelId::Explorer]);
        assert_eq!(left_top.active, DockPanelId::Explorer);

        let left_bottom = layout.left_bottom.as_ref().expect("left_bottom created");
        assert_eq!(left_bottom.tabs, vec![DockPanelId::Files]);
        assert_eq!(left_bottom.active, DockPanelId::Files);
        assert!(layout.has_left_split());

        let ws = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 720.0));
        let rects = layout.compute_zone_rects(ws);
        let top_rect = rects.left_top.expect("left_top rect");
        let bot_rect = rects.left_bottom.expect("left_bottom rect");
        assert!(top_rect.bottom() <= bot_rect.top());
        assert!((top_rect.width() - bot_rect.width()).abs() < 0.01);
    }

    #[test]
    fn move_properties_to_left_bottom_empties_right_dock_cleanly() {
        let mut layout = DockLayout::default();
        layout.remove_panel(DockPanelId::Terrain);
        layout.remove_panel(DockPanelId::Spline);
        layout.remove_panel(DockPanelId::World);
        layout.move_panel(DockPanelId::Properties, DockZone::LeftBottom);

        assert!(layout.right_top.is_none());
        assert!(!layout.has_right());

        let left_bottom = layout.left_bottom.as_ref().expect("left_bottom created");
        assert_eq!(left_bottom.tabs, vec![DockPanelId::Properties]);
        assert_eq!(left_bottom.active, DockPanelId::Properties);
        assert_eq!(
            layout.find_panel_zone(DockPanelId::Properties),
            Some(DockZone::LeftBottom)
        );
    }

    #[test]
    fn tick_animations_converges_smoothly_to_targets() {
        let mut layout = DockLayout::default();
        layout.set_left_width_target(300.0);
        layout.set_right_width_target(210.0);
        layout.set_bottom_height_target(240.0);
        layout.set_left_split_ratio_target(0.65);
        layout.dragging_panel = Some(DockPanelId::Files);
        layout.hovered_zone = Some(DockZone::LeftBottom);

        let mut still_running = true;
        let mut steps = 0;
        while still_running && steps < 240 {
            still_running = layout.tick_animations(1.0 / 60.0, 14.0);
            steps += 1;
        }

        assert!(!still_running);
        assert!((layout.left_width - 300.0).abs() < 0.01);
        assert!((layout.right_width - 210.0).abs() < 0.01);
        assert!((layout.bottom_height - 240.0).abs() < 0.01);
        assert!((layout.left_split_ratio - 0.65).abs() < 0.001);
        assert!((layout.drop_preview_alpha - 1.0).abs() < 0.01);

        layout.dragging_panel = None;
        layout.hovered_zone = None;
        let mut fading = true;
        let mut fade_steps = 0;
        while fading && fade_steps < 240 {
            fading = layout.tick_animations(1.0 / 60.0, 14.0);
            fade_steps += 1;
        }
        assert!(!fading);
        assert_eq!(layout.drop_preview_alpha, 0.0);
        assert!(layout.drop_preview_rect.is_none());
    }

    #[test]
    fn hit_test_zone_maps_edges_and_corners() {
        let ws = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 600.0));
        assert_eq!(hit_test_zone(ws, pos2(80.0, 100.0)), DockZone::LeftTop);
        assert_eq!(hit_test_zone(ws, pos2(80.0, 480.0)), DockZone::LeftBottom);
        assert_eq!(hit_test_zone(ws, pos2(920.0, 100.0)), DockZone::RightTop);
        assert_eq!(hit_test_zone(ws, pos2(920.0, 480.0)), DockZone::RightBottom);
        assert_eq!(hit_test_zone(ws, pos2(500.0, 520.0)), DockZone::Bottom);
    }

    #[test]
    fn dock_layout_serde_roundtrip() {
        let mut layout = DockLayout::default();
        layout.move_panel(DockPanelId::Files, DockZone::LeftBottom);
        let json = serde_json::to_string(&layout).expect("serialize dock layout");
        let decoded: DockLayout = serde_json::from_str(&json).expect("deserialize dock layout");
        assert_eq!(decoded.left_top, layout.left_top);
        assert_eq!(decoded.left_bottom, layout.left_bottom);
        assert_eq!(decoded.right_top, layout.right_top);
        assert!(decoded.dragging_panel.is_none());
        assert_eq!(decoded.drop_preview_alpha, 0.0);
    }

    #[test]
    fn drag_start_distance_is_mobile_friendly() {
        assert!((DRAG_START_DISTANCE - 10.0).abs() < 0.01);
    }
}
