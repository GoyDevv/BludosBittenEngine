use crate::icons;
use crate::model::{
    AnimEasing, AnimKeyframeData, AnimTrackData, AnimationClipEntry, GizmoMode, NodeKind,
};
use crate::studio::BbeStudioUi;
use egui::{
    Align, Align2, Button, Color32, CornerRadius, FontId, Frame, Id, Layout, Margin,
    PopupCloseBehavior, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, UiBuilder,
    pos2, vec2,
};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AnimatorViewMode {
    DopeSheet,
    Curves,
}

#[derive(Clone, Debug)]
pub struct AnimatorState {
    pub playing: bool,
    pub looping: bool,
    pub current_frame: f32,
    pub speed: f32,
    pub view_mode: AnimatorViewMode,
    pub auto_key: bool,
    pub ik_enabled: bool,
    pub selected_track_idx: Option<usize>,
    pub selected_keyframe: Option<(usize, u32)>,
    pub dragging_keyframe: Option<(usize, u32)>,
    pub clipboard_keyframe: Option<AnimKeyframeData>,
    pub default_easing: AnimEasing,
    pub view_start_frame: f32,
    pub view_end_frame: f32,
    pub save_as_name_buf: String,
    pub pending_save_temp: bool,
    pub pending_save_named: Option<String>,
    pub last_evaluated_frame: Option<f32>,
    pub last_evaluated_clip_id: Option<String>,
    pub pose_dirty: bool,
    pub track_scroll_y: f32,
    pub curves_channel: u8,
    pub rename_clip_open: bool,
    pub rename_clip_buf: String,
    pub rest_pose_snapshots: std::collections::HashMap<u32, ([f32; 3], [f32; 3], [f32; 3])>,
    pub crossfade_from_clip: Option<String>,
    pub crossfade_from_frame: f32,
    pub crossfade_elapsed: f32,
    pub crossfade_duration: f32,
}

impl Default for AnimatorState {
    fn default() -> Self {
        Self {
            playing: false,
            looping: true,
            current_frame: 0.0,
            speed: 1.0,
            view_mode: AnimatorViewMode::DopeSheet,
            auto_key: true,
            ik_enabled: false,
            selected_track_idx: Some(0),
            selected_keyframe: None,
            dragging_keyframe: None,
            clipboard_keyframe: None,
            default_easing: AnimEasing::EaseInOut,
            view_start_frame: 0.0,
            view_end_frame: 60.0,
            save_as_name_buf: String::new(),
            pending_save_temp: false,
            pending_save_named: None,
            last_evaluated_frame: None,
            last_evaluated_clip_id: None,
            pose_dirty: false,
            track_scroll_y: 0.0,
            curves_channel: 1,
            rename_clip_open: false,
            rename_clip_buf: String::new(),
            rest_pose_snapshots: std::collections::HashMap::new(),
            crossfade_from_clip: None,
            crossfade_from_frame: 0.0,
            crossfade_elapsed: 0.0,
            crossfade_duration: 0.0,
        }
    }
}

impl AnimatorState {
    pub fn current_frame_u32(&self) -> u32 {
        self.current_frame.round().max(0.0) as u32
    }

    pub fn take_pose_dirty(&mut self) -> bool {
        let was = self.pose_dirty;
        self.pose_dirty = false;
        was
    }

    pub fn start_crossfade(&mut self, from_clip: String, from_frame: f32, duration_secs: f32) {
        if duration_secs > 1e-4 && !from_clip.is_empty() {
            self.crossfade_from_clip = Some(from_clip);
            self.crossfade_from_frame = from_frame.max(0.0);
            self.crossfade_elapsed = 0.0;
            self.crossfade_duration = duration_secs.clamp(0.01, 5.0);
        } else {
            self.clear_crossfade();
        }
    }

    pub fn clear_crossfade(&mut self) {
        self.crossfade_from_clip = None;
        self.crossfade_from_frame = 0.0;
        self.crossfade_elapsed = 0.0;
        self.crossfade_duration = 0.0;
    }

    pub fn crossfade_weight(&self) -> Option<f32> {
        if self.crossfade_from_clip.is_none() || self.crossfade_duration <= 1e-4 {
            return None;
        }
        let raw = (self.crossfade_elapsed / self.crossfade_duration).clamp(0.0, 1.0);
        Some(raw * raw * (3.0 - 2.0 * raw))
    }

    pub fn tick(&mut self, dt_secs: f32, fps: u32, frame_count: u32) -> bool {
        if !self.playing || dt_secs <= 0.0 {
            return false;
        }
        let max_f = frame_count.max(1) as f32;
        let step = dt_secs * (fps.max(1) as f32) * self.speed.clamp(0.05, 4.0);
        self.current_frame += step;
        if self.current_frame > max_f {
            if self.looping {
                self.current_frame %= max_f;
            } else {
                self.current_frame = max_f;
                self.playing = false;
            }
        }
        if self.crossfade_from_clip.is_some() {
            self.crossfade_from_frame += step;
            self.crossfade_elapsed += dt_secs;
            if self.crossfade_elapsed >= self.crossfade_duration {
                self.clear_crossfade();
            }
        }
        true
    }
}

struct AnimPalette;
impl AnimPalette {
    const PANEL_BG: Color32 = Color32::from_rgb(11, 12, 15);
    const PANEL_BORDER: Color32 = Color32::from_rgb(34, 38, 47);
    const BAR_BG: Color32 = Color32::from_rgb(18, 20, 25);
    const BAR_BORDER: Color32 = Color32::from_rgb(35, 39, 48);
    const PILL_BG: Color32 = Color32::from_rgb(22, 24, 30);
    const PILL_BORDER: Color32 = Color32::from_rgb(42, 46, 56);
    const PILL_TEXT: Color32 = Color32::from_rgb(206, 210, 220);
    const PILL_ACTIVE_BG: Color32 = Color32::from_rgb(202, 207, 216);
    const PILL_ACTIVE_BORDER: Color32 = Color32::from_rgb(228, 232, 240);
    const PILL_ACTIVE_TEXT: Color32 = Color32::from_rgb(13, 15, 19);
    const TIMELINE_BG: Color32 = Color32::from_rgb(13, 14, 18);
    const ROW_SELECTED_BG: Color32 = Color32::from_rgb(33, 36, 45);
    const ROW_SELECTED_BORDER: Color32 = Color32::from_rgb(56, 62, 78);
    const GRID_LINE: Color32 = Color32::from_rgb(26, 29, 36);
    const GRID_MAJOR: Color32 = Color32::from_rgb(38, 42, 52);
    const TEXT_PRIMARY: Color32 = Color32::from_rgb(228, 232, 240);
    const TEXT_MUTED: Color32 = Color32::from_rgb(142, 148, 162);
    const DIAMOND_IDLE: Color32 = Color32::from_rgb(134, 140, 154);
    const DIAMOND_SELECTED: Color32 = Color32::WHITE;
    const PLAYHEAD: Color32 = Color32::WHITE;
}

fn pill_btn(
    ui: &mut egui::Ui,
    text: &str,
    active: bool,
    min_w: f32,
    height: f32,
) -> egui::Response {
    let (bg, border, fg) = if active {
        (
            AnimPalette::PILL_ACTIVE_BG,
            AnimPalette::PILL_ACTIVE_BORDER,
            AnimPalette::PILL_ACTIVE_TEXT,
        )
    } else {
        (
            AnimPalette::PILL_BG,
            AnimPalette::PILL_BORDER,
            AnimPalette::PILL_TEXT,
        )
    };
    ui.add(
        Button::new(RichText::new(text).size(10.5).color(fg))
            .fill(bg)
            .stroke(Stroke::new(1.0_f32, border))
            .corner_radius(CornerRadius::same(7))
            .min_size(vec2(min_w, height)),
    )
}

fn draw_diamond(painter: &egui::Painter, center: Pos2, radius: f32, fill: Color32, stroke: Stroke) {
    let pts = vec![
        pos2(center.x, center.y - radius),
        pos2(center.x + radius, center.y),
        pos2(center.x, center.y + radius),
        pos2(center.x - radius, center.y),
    ];
    painter.add(egui::Shape::convex_polygon(pts, fill, stroke));
}

pub fn apply_animator_pose_to_scene(studio: &mut BbeStudioUi) -> bool {
    let Some(player_id) = studio
        .scene
        .resolve_animation_player_node(studio.selected_node_id)
    else {
        return false;
    };
    let frame = studio.animator.current_frame;
    let cf_info = studio
        .animator
        .crossfade_weight()
        .and_then(|w| {
            studio
                .animator
                .crossfade_from_clip
                .as_ref()
                .map(|c| (c.clone(), studio.animator.crossfade_from_frame, w))
        });
    let Some((clip_id, samples)) = studio.scene.node_by_id(player_id).and_then(|player| {
        let clip = player
            .animation_player
            .clips
            .iter()
            .find(|c| c.name == player.animation_player.active_clip)
            .or_else(|| player.animation_player.clips.first())?;
        let fps = clip.fps.max(1);
        let time_secs = frame / fps as f32;
        let prev_map: std::collections::HashMap<String, ([f32; 3], [f32; 4], [f32; 3])> =
            if let Some((ref from_name, from_frame, _)) = cf_info {
                if let Some(prev_clip) = player
                    .animation_player
                    .clips
                    .iter()
                    .find(|c| c.name == *from_name || c.id == *from_name)
                {
                    let pfps = prev_clip.fps.max(1);
                    let pmax = prev_clip.frame_count.max(1) as f32;
                    let ptime = (from_frame % pmax) / pfps as f32;
                    let mut m = std::collections::HashMap::with_capacity(prev_clip.tracks.len());
                    for tr in &prev_clip.tracks {
                        if let Some(sample) = tr.sample_at_time(ptime, pfps) {
                            m.insert(tr.target_name.clone(), sample);
                        }
                    }
                    m
                } else {
                    std::collections::HashMap::new()
                }
            } else {
                std::collections::HashMap::new()
            };
        let cf_w = cf_info.as_ref().map(|(_, _, w)| *w).unwrap_or(1.0);
        let mut out: Vec<(Option<u32>, String, [f32; 3], [f32; 4], [f32; 3])> = Vec::new();
        for tr in &clip.tracks {
            if let Some((mut pos, mut rot_q, mut scl)) = tr.sample_at_time(time_secs, fps) {
                if let Some((ppos, prot, pscl)) = prev_map.get(&tr.target_name) {
                    pos = [
                        ppos[0] + (pos[0] - ppos[0]) * cf_w,
                        ppos[1] + (pos[1] - ppos[1]) * cf_w,
                        ppos[2] + (pos[2] - ppos[2]) * cf_w,
                    ];
                    scl = [
                        pscl[0] + (scl[0] - pscl[0]) * cf_w,
                        pscl[1] + (scl[1] - pscl[1]) * cf_w,
                        pscl[2] + (scl[2] - pscl[2]) * cf_w,
                    ];
                    let qa = glam::Quat::from_xyzw(prot[0], prot[1], prot[2], prot[3]).normalize();
                    let mut qb = glam::Quat::from_xyzw(rot_q[0], rot_q[1], rot_q[2], rot_q[3]).normalize();
                    if qa.dot(qb) < 0.0 {
                        qb = -qb;
                    }
                    let blended = qa.slerp(qb, cf_w).normalize();
                    rot_q = [blended.x, blended.y, blended.z, blended.w];
                }
                out.push((tr.target_node_id, tr.target_name.clone(), pos, rot_q, scl));
            }
        }
        Some((clip.id.clone(), out))
    }) else {
        return false;
    };

    if samples.is_empty() {
        return false;
    }

    let mut descendants = vec![player_id];
    let mut cursor = 0usize;
    while cursor < descendants.len() {
        let pid = descendants[cursor];
        cursor += 1;
        for n in &studio.scene.nodes {
            if n.parent_id == Some(pid) && !descendants.contains(&n.id) {
                descendants.push(n.id);
            }
        }
    }

    let mut applied = false;
    let mut non_bone_modified = false;
    for (tid_opt, tname, pos, rot_q, scl) in samples {
        let resolved_id = tid_opt
            .filter(|id| studio.scene.node_by_id(*id).is_some())
            .or_else(|| {
                descendants.iter().copied().find(|&id| {
                    studio
                        .scene
                        .node_by_id(id)
                        .is_some_and(|n| n.name == tname)
                })
            });
        if let Some(target_id) = resolved_id {
            if let Some(target) = studio.scene.node_by_id_mut(target_id) {
                studio.animator.rest_pose_snapshots.entry(target_id).or_insert((
                    target.transform.position,
                    target.transform.rotation_deg,
                    target.transform.scale,
                ));
                target.transform.position = pos;
                target.transform.rotation_deg = crate::model::quat_to_euler_yxz_deg(rot_q);
                target.transform.runtime_rotation_quat = Some(rot_q);
                target.transform.scale = scl;
                applied = true;
                if target.kind != NodeKind::Bone3D {
                    non_bone_modified = true;
                }
            }
        }
    }

    studio.animator.last_evaluated_frame = Some(frame);
    studio.animator.last_evaluated_clip_id = Some(clip_id);
    if applied {
        studio.animator.pose_dirty = true;
    }
    if non_bone_modified {
        studio.bump_scene_revision();
    }
    applied
}

pub fn stop_animator_and_restore_pose(studio: &mut BbeStudioUi) {
    let was_active = studio.animator.playing
        || studio.animator.last_evaluated_frame.is_some()
        || !studio.animator.rest_pose_snapshots.is_empty()
        || studio.animator.current_frame > 0.0;
    studio.animator.playing = false;
    studio.animator.current_frame = 0.0;
    studio.animator.last_evaluated_frame = None;
    studio.animator.last_evaluated_clip_id = None;
    studio.animator.clear_crossfade();
    studio.animator.dragging_keyframe = None;

    let snapshots: Vec<(u32, ([f32; 3], [f32; 3], [f32; 3]))> =
        studio.animator.rest_pose_snapshots.drain().collect();
    let mut restored_any = false;
    for (nid, (pos, rot, scl)) in snapshots {
        if let Some(node) = studio.scene.node_by_id_mut(nid) {
            if node.kind == NodeKind::Bone3D {
                node.transform.position = node.bone.bind_position;
                node.transform.rotation_deg = node.bone.bind_rotation_deg;
                node.transform.scale = node.bone.bind_scale;
            } else {
                node.transform.position = pos;
                node.transform.rotation_deg = rot;
                node.transform.scale = scl;
            }
            node.transform.runtime_rotation_quat = None;
            restored_any = true;
        }
    }

    if let Some(player_id) = studio
        .scene
        .resolve_animation_player_node(studio.selected_node_id)
    {
        let mut descendants = vec![player_id];
        let mut cursor = 0usize;
        while cursor < descendants.len() {
            let pid = descendants[cursor];
            cursor += 1;
            for n in &studio.scene.nodes {
                if n.parent_id == Some(pid) && !descendants.contains(&n.id) {
                    descendants.push(n.id);
                }
            }
        }
        for nid in descendants {
            if let Some(node) = studio.scene.node_by_id_mut(nid) {
                if node.kind == NodeKind::Bone3D {
                    node.transform.position = node.bone.bind_position;
                    node.transform.rotation_deg = node.bone.bind_rotation_deg;
                    node.transform.scale = node.bone.bind_scale;
                    restored_any = true;
                }
            }
        }
    }

    if was_active || restored_any {
        studio.animator.pose_dirty = true;
        studio.bump_scene_revision();
    }
}

pub fn capture_auto_keyframe_for_node(studio: &mut BbeStudioUi, moved_node_id: u32) -> bool {
    if !studio.animator.auto_key {
        return false;
    }
    let animator_open = studio.animator_split_mode
        || studio.animator_fullscreen
        || (studio.bottom_expanded && studio.bottom_tab == crate::studio::BottomTab::Animator);
    if !animator_open {
        return false;
    }
    let Some(player_id) = studio
        .scene
        .resolve_animation_player_node(Some(moved_node_id))
    else {
        return false;
    };
    let Some((target_name, pos, rot, scl)) = studio.scene.node_by_id(moved_node_id).map(|n| {
        (
            n.name.clone(),
            n.transform.position,
            n.transform.rotation_deg,
            n.transform.scale,
        )
    }) else {
        return false;
    };
    let frame = studio.animator.current_frame_u32();
    let easing = studio.animator.default_easing;

    let mut changed = false;
    if let Some(player) = studio.scene.node_by_id_mut(player_id) {
        let active_idx = player
            .animation_player
            .clips
            .iter()
            .position(|c| c.name == player.animation_player.active_clip)
            .unwrap_or(0);
        let clip_opt = player.animation_player.clips.get_mut(active_idx);
        if let Some(clip) = clip_opt {
            if frame > clip.frame_count {
                clip.frame_count = frame;
                clip.duration_secs = clip.frame_count as f32 / (clip.fps.max(1) as f32);
            }
            let kf = AnimKeyframeData {
                frame,
                position: pos,
                rotation_deg: rot,
                scale: scl,
                easing,
                    ..Default::default()
                };
            if let Some(tr) = clip
                .tracks
                .iter_mut()
                .find(|t| t.target_node_id == Some(moved_node_id) || t.target_name == target_name)
            {
                tr.target_node_id = Some(moved_node_id);
                tr.upsert_keyframe(kf);
            } else {
                let mut tr = AnimTrackData {
                    target_node_id: Some(moved_node_id),
                    target_name,
                    keyframes: Vec::new(),
                    expanded: true,
                };
                tr.upsert_keyframe(kf);
                clip.tracks.push(tr);
                clip.channel_count = clip.tracks.len() as u32;
            }
            changed = true;
        }
    }

    if changed {
        studio.animator.pending_save_temp = true;
        studio.dirty = true;
    }
    changed
}

pub fn render_animator_panel(
    studio: &mut BbeStudioUi,
    ui: &mut egui::Ui,
    rect: Rect,
    in_split_mode: bool,
) {
    let player_id_opt = studio
        .scene
        .resolve_animation_player_node(studio.selected_node_id);

    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.shrink_clip_rect(rect);
        Frame::new()
            .fill(AnimPalette::PANEL_BG)
            .stroke(Stroke::new(1.0_f32, AnimPalette::PANEL_BORDER))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.set_min_size(vec2(
                    (rect.width() - 16.0).max(40.0),
                    (rect.height() - 16.0).max(40.0),
                ));
                ui.spacing_mut().item_spacing = vec2(5.0, 6.0);

                let Some(player_id) = player_id_opt else {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new(
                                "Select a model with an Animation Player component to edit animations.",
                            )
                            .size(11.0)
                            .color(AnimPalette::TEXT_MUTED),
                        );
                    });
                    return;
                };

                let (rig_name, clip_names, active_clip_idx) = {
                    let Some(player) = studio.scene.node_by_id(player_id) else {
                        return;
                    };
                    let names: Vec<String> = player
                        .animation_player
                        .clips
                        .iter()
                        .map(|c| c.name.clone())
                        .collect();
                    let idx = player
                        .animation_player
                        .clips
                        .iter()
                        .position(|c| c.name == player.animation_player.active_clip)
                        .unwrap_or(0);
                    (player.name.clone(), names, idx)
                };

                if clip_names.is_empty() {
                    let new_id = studio.scene.generate_unique_anim_id();
                    if let Some(player) = studio.scene.node_by_id_mut(player_id) {
                        let mut clip = AnimationClipEntry::new_empty(new_id, "Idle");
                        clip.duration_secs = clip.frame_count as f32 / (clip.fps.max(1) as f32);
                        player.animation_player.active_clip = clip.name.clone();
                        player.animation_player.clips.push(clip);
                    }
                    studio.dirty = true;
                }

                let mut clip_clone = studio
                    .scene
                    .node_by_id(player_id)
                    .and_then(|p| p.animation_player.clips.get(active_clip_idx).cloned())
                    .unwrap_or_default();

                if clip_clone.tracks.is_empty() {
                    let mut initial_tracks = Vec::new();
                    let mut stack = vec![player_id];
                    let mut idx = 0usize;
                    while idx < stack.len() {
                        let pid = stack[idx];
                        idx += 1;
                        for n in &studio.scene.nodes {
                            if n.parent_id == Some(pid) {
                                stack.push(n.id);
                                if matches!(
                                    n.kind,
                                    NodeKind::Bone3D | NodeKind::Mesh3D | NodeKind::Node3D
                                ) {
                                    initial_tracks.push(AnimTrackData {
                                        target_node_id: Some(n.id),
                                        target_name: n.name.clone(),
                                        keyframes: Vec::new(),
                                        expanded: true,
                                    });
                                }
                            }
                        }
                    }
                    if initial_tracks.is_empty() {
                        initial_tracks.push(AnimTrackData {
                            target_node_id: Some(player_id),
                            target_name: rig_name.clone(),
                            keyframes: Vec::new(),
                            expanded: true,
                        });
                    }
                    clip_clone.tracks = initial_tracks;
                    clip_clone.channel_count = clip_clone.tracks.len() as u32;
                }

                let total_frames = clip_clone.frame_count.max(1);
                if studio.animator.view_end_frame <= studio.animator.view_start_frame {
                    studio.animator.view_start_frame = 0.0;
                    studio.animator.view_end_frame = total_frames as f32;
                }
                studio.animator.current_frame =
                    studio.animator.current_frame.clamp(0.0, total_frames as f32);

                let mut clip_modified = false;
                let mut pose_needs_eval = false;
                let mut pending_new_clip = false;
                let mut pending_switch_clip: Option<String> = None;
                let mut pending_delete_clip = false;
                let mut pending_rename_clip: Option<String> = None;
                let mut pending_load_anim_path: Option<std::path::PathBuf> = None;
                let mut pending_undo = false;
                let mut pending_redo = false;
                let mut pending_select_node: Option<u32> = None;
                let mut pending_attach_part: Option<(u32, u32, bool)> = None;
                let mut pending_detach_part: Option<u32> = None;
                let mut pending_key_part: Option<u32> = None;
                let mut pushed_undo_for_drag = false;

                let cur_f = studio.animator.current_frame_u32();

                Frame::new()
                    .fill(AnimPalette::BAR_BG)
                    .stroke(Stroke::new(1.0_f32, AnimPalette::BAR_BORDER))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(8, 5))
                    .show(ui, |ui| {
                        ui.set_width((ui.available_width() - 2.0).max(40.0));
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            let right_controls_w = 96.0;
                            let scroll_w = (ui.available_width() - right_controls_w).max(80.0);

                            ui.allocate_ui(vec2(scroll_w, 26.0), |ui| {
                                ScrollArea::horizontal()
                                    .id_salt("bbe_anim_top_bar_scroll")
                                    .scroll_bar_visibility(
                                        egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                                    )
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 5.0;
                                            ui.label(
                                                RichText::new("BludosMate")
                                                    .size(11.5)
                                                    .strong()
                                                    .color(AnimPalette::TEXT_PRIMARY),
                                            );
                                            ui.label(
                                                RichText::new("|")
                                                    .size(12.0)
                                                    .color(AnimPalette::BAR_BORDER),
                                            );

                                            let clip_popup_id =
                                                ui.make_persistent_id("bbe_anim_clip_menu");
                                            let clip_btn = pill_btn(
                                                ui,
                                                &format!(
                                                    "{} {}",
                                                    clip_clone.name,
                                                    icons::CHEVRON_DOWN
                                                ),
                                                false,
                                                64.0,
                                                24.0,
                                            );
                                            if clip_btn.clicked() {
                                                ui.memory_mut(|m| m.toggle_popup(clip_popup_id));
                                            }
                                            egui::popup_below_widget(
                                                ui,
                                                clip_popup_id,
                                                &clip_btn,
                                                PopupCloseBehavior::CloseOnClick,
                                                |ui| {
                                                    ui.set_min_width(156.0);
                                                    for cname in &clip_names {
                                                        let active = *cname == clip_clone.name;
                                                        let lbl = if active {
                                                            format!("{}  {cname}", icons::CHECK)
                                                        } else {
                                                            cname.clone()
                                                        };
                                                        if ui.button(lbl).clicked() {
                                                            pending_switch_clip =
                                                                Some(cname.clone());
                                                        }
                                                    }
                                                    ui.separator();
                                                    if ui
                                                        .button(format!(
                                                            "{} New Clip",
                                                            icons::PLUS
                                                        ))
                                                        .clicked()
                                                    {
                                                        pending_new_clip = true;
                                                    }
                                                    if ui
                                                        .button(format!(
                                                            "{} Rename Clip",
                                                            icons::PEN_TOOL
                                                        ))
                                                        .clicked()
                                                    {
                                                        studio.animator.rename_clip_open = true;
                                                        studio.animator.rename_clip_buf =
                                                            clip_clone.name.clone();
                                                    }
                                                    if ui
                                                        .button(format!(
                                                            "{} Save .anim",
                                                            icons::SAVE
                                                        ))
                                                        .clicked()
                                                    {
                                                        studio.animator.pending_save_named =
                                                            Some(clip_clone.name.clone());
                                                    }
                                                    if let Some(proj) = studio.active_project.as_ref() {
                                                        let anim_dir = studio.storage.animations_dir(proj);
                                                        let mut saved_files: Vec<std::path::PathBuf> =
                                                            std::fs::read_dir(&anim_dir)
                                                                .ok()
                                                                .into_iter()
                                                                .flatten()
                                                                .flatten()
                                                                .map(|e| e.path())
                                                                .filter(|path| {
                                                                    path.extension()
                                                                        .and_then(|e| e.to_str())
                                                                        .is_some_and(|e| {
                                                                            e.eq_ignore_ascii_case("anim")
                                                                        })
                                                                })
                                                                .collect();
                                                        saved_files.sort();
                                                        if !saved_files.is_empty() {
                                                            ui.separator();
                                                            ui.label(
                                                                RichText::new("Load .anim")
                                                                    .size(9.5)
                                                                    .color(AnimPalette::TEXT_MUTED),
                                                            );
                                                            for fpath in saved_files.into_iter().take(12) {
                                                                let fname = fpath
                                                                    .file_name()
                                                                    .and_then(|n| n.to_str())
                                                                    .unwrap_or("clip.anim");
                                                                if ui.button(format!("{} {fname}", icons::FOLDER_OPEN)).clicked() {
                                                                    pending_load_anim_path = Some(fpath);
                                                                }
                                                            }
                                                        }
                                                    }
                                                    if clip_names.len() > 1
                                                        && ui
                                                            .button(format!(
                                                                "{} Delete Clip",
                                                                icons::TRASH_2
                                                            ))
                                                            .clicked()
                                                    {
                                                        pending_delete_clip = true;
                                                    }
                                                },
                                            );

                                            if pill_btn(
                                                ui,
                                                &format!("{} Rotate", icons::ROTATE_CCW),
                                                studio.gizmo_mode == GizmoMode::Rotate,
                                                64.0,
                                                24.0,
                                            )
                                            .clicked()
                                            {
                                                studio.gizmo_mode = GizmoMode::Rotate;
                                            }
                                            if pill_btn(
                                                ui,
                                                &format!("{} Move", icons::MOVE),
                                                studio.gizmo_mode == GizmoMode::Move,
                                                60.0,
                                                24.0,
                                            )
                                            .clicked()
                                            {
                                                studio.gizmo_mode = GizmoMode::Move;
                                            }
                                            if pill_btn(
                                                ui,
                                                &format!("{} Scale", icons::SCALE_3D),
                                                studio.gizmo_mode == GizmoMode::Scale,
                                                58.0,
                                                24.0,
                                            )
                                            .clicked()
                                            {
                                                studio.gizmo_mode = GizmoMode::Scale;
                                            }

                                            let space_lbl = if studio.gizmo_space_local {
                                                format!("{} Local", icons::BOX)
                                            } else {
                                                format!("{} World", icons::GLOBE)
                                            };
                                            if pill_btn(ui, &space_lbl, false, 62.0, 24.0).clicked()
                                            {
                                                studio.gizmo_space_local = !studio.gizmo_space_local;
                                            }

                                            if pill_btn(
                                                ui,
                                                &format!("{} Auto", icons::KEY_ROUND),
                                                studio.animator.auto_key,
                                                56.0,
                                                24.0,
                                            )
                                            .on_hover_text("Auto-Keyframe on gizmo move")
                                            .clicked()
                                            {
                                                studio.animator.auto_key =
                                                    !studio.animator.auto_key;
                                            }

                                            let attach_popup_id =
                                                ui.make_persistent_id("bbe_bludosmate_attach_menu");
                                            let sel_is_attached = studio
                                                .selected_node_id
                                                .and_then(|id| studio.scene.node_by_id(id))
                                                .and_then(|n| n.parent_id)
                                                .and_then(|pid| studio.scene.node_by_id(pid))
                                                .is_some_and(|p| p.kind == NodeKind::Bone3D);
                                            let attach_btn = pill_btn(
                                                ui,
                                                &format!("{} Attach", icons::LINK),
                                                sel_is_attached,
                                                62.0,
                                                24.0,
                                            )
                                            .on_hover_text("Attach or align a part/prop to a bone");
                                            if attach_btn.clicked() {
                                                ui.memory_mut(|m| m.toggle_popup(attach_popup_id));
                                            }
                                            egui::popup_below_widget(
                                                ui,
                                                attach_popup_id,
                                                &attach_btn,
                                                PopupCloseBehavior::CloseOnClickOutside,
                                                |ui| {
                                                    ui.set_min_width(248.0);
                                                    ui.label(
                                                        RichText::new("BludosMate Part Attach")
                                                            .size(11.0)
                                                            .strong()
                                                            .color(AnimPalette::TEXT_PRIMARY),
                                                    );
                                                    ui.add_space(4.0);
                                                    let rig_bones: Vec<(u32, String)> = studio
                                                        .scene
                                                        .nodes
                                                        .iter()
                                                        .filter(|n| n.kind == NodeKind::Bone3D)
                                                        .map(|n| (n.id, n.name.clone()))
                                                        .collect();
                                                    let part_candidates: Vec<(u32, String)> = studio
                                                        .scene
                                                        .nodes
                                                        .iter()
                                                        .filter(|n| {
                                                            n.kind.is_3d()
                                                                && n.kind != NodeKind::Bone3D
                                                                && n.kind != NodeKind::Skeleton3D
                                                                && n.kind != NodeKind::Environment
                                                                && n.id != player_id
                                                        })
                                                        .map(|n| (n.id, n.name.clone()))
                                                        .collect();
                                                    if rig_bones.is_empty() || part_candidates.is_empty() {
                                                        ui.label(
                                                            RichText::new(
                                                                "Add a skeleton with bones and a 3D part/prop to attach.",
                                                            )
                                                            .size(10.0)
                                                            .color(AnimPalette::TEXT_MUTED),
                                                        );
                                                    } else {
                                                        let part_key = Id::new(("bbe_bm_attach_part", player_id));
                                                        let bone_key = Id::new(("bbe_bm_attach_bone", player_id));
                                                        let mut picked_part = ui
                                                            .ctx()
                                                            .data(|d| d.get_temp::<u32>(part_key));
                                                        if let Some(sel_id) = studio.selected_node_id {
                                                            if part_candidates.iter().any(|(id, _)| *id == sel_id) {
                                                                picked_part = Some(sel_id);
                                                            }
                                                        }
                                                        if picked_part.is_none_or(|pid| {
                                                            !part_candidates.iter().any(|(id, _)| *id == pid)
                                                        }) {
                                                            picked_part = part_candidates.first().map(|(id, _)| *id);
                                                        }
                                                        let Some(cur_part_id) = picked_part else {
                                                            return;
                                                        };
                                                        let cur_part_name = part_candidates
                                                            .iter()
                                                            .find(|(id, _)| *id == cur_part_id)
                                                            .map(|(_, s)| s.clone())
                                                            .unwrap_or_default();
                                                        egui::ComboBox::from_id_salt("bbe_bm_part_combo")
                                                            .width(232.0)
                                                            .selected_text(format!("Part: {cur_part_name}"))
                                                            .show_ui(ui, |ui| {
                                                                for (pid, pname) in &part_candidates {
                                                                    if ui
                                                                        .selectable_label(
                                                                            *pid == cur_part_id,
                                                                            pname,
                                                                        )
                                                                        .clicked()
                                                                    {
                                                                        picked_part = Some(*pid);
                                                                        ui.ctx().data_mut(|d| {
                                                                            d.insert_temp(part_key, *pid);
                                                                        });
                                                                    }
                                                                }
                                                            });
                                                        let cur_part_id = picked_part.unwrap_or(cur_part_id);
                                                        ui.ctx().data_mut(|d| {
                                                            d.insert_temp(part_key, cur_part_id);
                                                        });
                                                        let current_parent_bone = studio
                                                            .scene
                                                            .node_by_id(cur_part_id)
                                                            .and_then(|n| n.parent_id)
                                                            .and_then(|pid| studio.scene.node_by_id(pid))
                                                            .filter(|p| p.kind == NodeKind::Bone3D)
                                                            .map(|p| p.id);
                                                        let mut picked_bone = ui
                                                            .ctx()
                                                            .data(|d| d.get_temp::<u32>(bone_key));
                                                        if picked_bone.is_none_or(|bid| {
                                                            !rig_bones.iter().any(|(id, _)| *id == bid)
                                                        }) {
                                                            picked_bone = current_parent_bone
                                                                .or_else(|| rig_bones.first().map(|(id, _)| *id));
                                                        }
                                                        let Some(cur_bone_id) = picked_bone else {
                                                            return;
                                                        };
                                                        let cur_bone_name = rig_bones
                                                            .iter()
                                                            .find(|(id, _)| *id == cur_bone_id)
                                                            .map(|(_, s)| s.clone())
                                                            .unwrap_or_default();
                                                        egui::ComboBox::from_id_salt("bbe_bm_bone_combo")
                                                            .width(232.0)
                                                            .selected_text(format!("Bone: {cur_bone_name}"))
                                                            .show_ui(ui, |ui| {
                                                                for (bid, bname) in &rig_bones {
                                                                    if ui
                                                                        .selectable_label(
                                                                            *bid == cur_bone_id,
                                                                            bname,
                                                                        )
                                                                        .clicked()
                                                                    {
                                                                        picked_bone = Some(*bid);
                                                                        ui.ctx().data_mut(|d| {
                                                                            d.insert_temp(bone_key, *bid);
                                                                        });
                                                                    }
                                                                }
                                                            });
                                                        let cur_bone_id = picked_bone.unwrap_or(cur_bone_id);
                                                        ui.ctx().data_mut(|d| {
                                                            d.insert_temp(bone_key, cur_bone_id);
                                                        });
                                                        ui.add_space(4.0);
                                                        ui.horizontal(|ui| {
                                                            if pill_btn(ui, "Keep Pose", false, 76.0, 22.0)
                                                                .on_hover_text("Attach to bone preserving current world pose")
                                                                .clicked()
                                                            {
                                                                pending_attach_part =
                                                                    Some((cur_part_id, cur_bone_id, false));
                                                            }
                                                            if pill_btn(ui, "Snap Grip", true, 76.0, 22.0)
                                                                .on_hover_text("Snap directly to bone grip preserving world scale")
                                                                .clicked()
                                                            {
                                                                pending_attach_part =
                                                                    Some((cur_part_id, cur_bone_id, true));
                                                            }
                                                            if current_parent_bone.is_some()
                                                                && pill_btn(ui, "Detach", false, 64.0, 22.0)
                                                                    .clicked()
                                                            {
                                                                pending_detach_part = Some(cur_part_id);
                                                            }
                                                        });
                                                        if current_parent_bone.is_some() {
                                                            ui.add_space(5.0);
                                                            ui.label(
                                                                RichText::new("Grip Offset (Bone Local)")
                                                                    .size(10.0)
                                                                    .color(AnimPalette::TEXT_MUTED),
                                                            );
                                                            if let Some(pnode) =
                                                                studio.scene.node_by_id_mut(cur_part_id)
                                                            {
                                                                let mut tf_changed = false;
                                                                ui.horizontal(|ui| {
                                                                    ui.label(RichText::new("Pos").size(10.0));
                                                                    for axis in 0..3 {
                                                                        if ui
                                                                            .add(
                                                                                egui::DragValue::new(
                                                                                    &mut pnode.transform.position[axis],
                                                                                )
                                                                                .speed(0.01)
                                                                                .max_decimals(3),
                                                                            )
                                                                            .changed()
                                                                        {
                                                                            tf_changed = true;
                                                                        }
                                                                    }
                                                                });
                                                                ui.horizontal(|ui| {
                                                                    ui.label(RichText::new("Rot").size(10.0));
                                                                    for axis in 0..3 {
                                                                        if ui
                                                                            .add(
                                                                                egui::DragValue::new(
                                                                                    &mut pnode.transform.rotation_deg[axis],
                                                                                )
                                                                                .speed(1.0)
                                                                                .suffix("°")
                                                                                .max_decimals(1),
                                                                            )
                                                                            .changed()
                                                                        {
                                                                            tf_changed = true;
                                                                        }
                                                                    }
                                                                });
                                                                if tf_changed {
                                                                    studio.dirty = true;
                                                                    studio.bump_scene_revision();
                                                                }
                                                            }
                                                            ui.add_space(3.0);
                                                            if pill_btn(
                                                                ui,
                                                                &format!("{} Key Grip", icons::KEY_ROUND),
                                                                false,
                                                                84.0,
                                                                22.0,
                                                            )
                                                            .on_hover_text("Keyframe attached part offset at current frame")
                                                            .clicked()
                                                            {
                                                                pending_key_part = Some(cur_part_id);
                                                            }
                                                        }
                                                    }
                                                },
                                            );

                                            if pill_btn(ui, icons::UNDO_2, false, 28.0, 24.0)
                                                .on_hover_text("Undo")
                                                .clicked()
                                            {
                                                pending_undo = true;
                                            }
                                            if pill_btn(ui, icons::REDO_2, false, 28.0, 24.0)
                                                .on_hover_text("Redo")
                                                .clicked()
                                            {
                                                pending_redo = true;
                                            }

                                            pill_btn(
                                                ui,
                                                &format!("F{cur_f} / {total_frames}"),
                                                false,
                                                62.0,
                                                24.0,
                                            );
                                        });
                                    });
                            });

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                if pill_btn(ui, icons::X, false, 26.0, 24.0)
                                    .on_hover_text("Close BludosMate")
                                    .clicked()
                                {
                                    studio.close_animator();
                                }
                                if pill_btn(
                                    ui,
                                    icons::MAXIMIZE,
                                    studio.animator_fullscreen,
                                    26.0,
                                    24.0,
                                )
                                .on_hover_text("Fullscreen BludosMate")
                                .clicked()
                                {
                                    studio.animator_fullscreen = !studio.animator_fullscreen;
                                    if studio.animator_fullscreen {
                                        studio.animator_split_mode = false;
                                    }
                                }
                                if pill_btn(
                                    ui,
                                    icons::COLUMNS_2,
                                    in_split_mode || studio.animator_split_mode,
                                    26.0,
                                    24.0,
                                )
                                .on_hover_text("Split-Screen (3D Viewport + BludosMate)")
                                .clicked()
                                {
                                    studio.animator_split_mode = !studio.animator_split_mode;
                                    if studio.animator_split_mode {
                                        studio.animator_fullscreen = false;
                                    }
                                }
                            });
                        });
                    });

                Frame::new()
                    .fill(AnimPalette::BAR_BG)
                    .stroke(Stroke::new(1.0_f32, AnimPalette::BAR_BORDER))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(8, 5))
                    .show(ui, |ui| {
                        ui.set_width((ui.available_width() - 2.0).max(40.0));
                        ScrollArea::horizontal()
                            .id_salt("bbe_anim_transport_scroll")
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                            )
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    if pill_btn(
                                        ui,
                                        icons::PAUSE,
                                        !studio.animator.playing,
                                        30.0,
                                        26.0,
                                    )
                                    .on_hover_text("Pause")
                                    .clicked()
                                    {
                                        studio.animator.playing = false;
                                    }
                                    if pill_btn(ui, icons::FAST_FORWARD, false, 30.0, 26.0)
                                        .on_hover_text("Step Frame Forward")
                                        .clicked()
                                    {
                                        studio.animator.playing = false;
                                        studio.animator.current_frame =
                                            (studio.animator.current_frame + 1.0)
                                                .min(total_frames as f32);
                                        pose_needs_eval = true;
                                    }
                                    if pill_btn(
                                        ui,
                                        icons::PLAY,
                                        studio.animator.playing,
                                        30.0,
                                        26.0,
                                    )
                                    .on_hover_text("Play")
                                    .clicked()
                                    {
                                        studio.animator.playing = true;
                                    }
                                    if pill_btn(
                                        ui,
                                        icons::REPEAT,
                                        studio.animator.looping,
                                        30.0,
                                        26.0,
                                    )
                                    .on_hover_text("Loop Playback")
                                    .clicked()
                                    {
                                        studio.animator.looping = !studio.animator.looping;
                                        clip_clone.looping = studio.animator.looping;
                                        clip_modified = true;
                                    }

                                    if pill_btn(
                                        ui,
                                        &format!("{} DopeSheet", icons::ACTIVITY),
                                        studio.animator.view_mode == AnimatorViewMode::DopeSheet,
                                        84.0,
                                        26.0,
                                    )
                                    .clicked()
                                    {
                                        studio.animator.view_mode = AnimatorViewMode::DopeSheet;
                                    }
                                    if pill_btn(
                                        ui,
                                        &format!("{} Curves", icons::LINE_CHART),
                                        studio.animator.view_mode == AnimatorViewMode::Curves,
                                        72.0,
                                        26.0,
                                    )
                                    .clicked()
                                    {
                                        studio.animator.view_mode = AnimatorViewMode::Curves;
                                    }
                                    if pill_btn(
                                        ui,
                                        &format!("{} IK", icons::BONE),
                                        studio.animator.ik_enabled,
                                        48.0,
                                        26.0,
                                    )
                                    .clicked()
                                    {
                                        studio.animator.ik_enabled = !studio.animator.ik_enabled;
                                    }

                                    if pill_btn(
                                        ui,
                                        &format!("{} Key +", icons::KEY_ROUND),
                                        false,
                                        58.0,
                                        26.0,
                                    )
                                    .on_hover_text("Insert keyframe at current frame")
                                    .clicked()
                                    {
                                        let tr_idx = studio
                                            .animator
                                            .selected_track_idx
                                            .unwrap_or(0)
                                            .min(clip_clone.tracks.len().saturating_sub(1));
                                        if let Some(tr) = clip_clone.tracks.get_mut(tr_idx) {
                                            let (pos, rot, scl) = tr
                                                .target_node_id
                                                .and_then(|id| studio.scene.node_by_id(id))
                                                .map(|n| {
                                                    (
                                                        n.transform.position,
                                                        n.transform.rotation_deg,
                                                        n.transform.scale,
                                                    )
                                                })
                                                .unwrap_or((
                                                    [0.0, 0.0, 0.0],
                                                    [0.0, 0.0, 0.0],
                                                    [1.0, 1.0, 1.0],
                                                ));
                                            tr.upsert_keyframe(AnimKeyframeData {
                                                frame: cur_f,
                                                position: pos,
                                                rotation_deg: rot,
                                                scale: scl,
                                                easing: studio.animator.default_easing,
                    ..Default::default()
                });
                                            studio.animator.selected_keyframe =
                                                Some((tr_idx, cur_f));
                                            clip_modified = true;
                                        }
                                    }

                                    if pill_btn(ui, icons::TRASH_2, false, 28.0, 26.0)
                                        .on_hover_text("Delete selected keyframe")
                                        .clicked()
                                    {
                                        if let Some((t_idx, kf_frame)) =
                                            studio.animator.selected_keyframe
                                        {
                                            if let Some(tr) = clip_clone.tracks.get_mut(t_idx) {
                                                if tr.remove_keyframe(kf_frame) {
                                                    studio.animator.selected_keyframe = None;
                                                    clip_modified = true;
                                                }
                                            }
                                        }
                                    }

                                    if pill_btn(ui, icons::CLIPBOARD_COPY, false, 28.0, 26.0)
                                        .on_hover_text("Copy selected keyframe")
                                        .clicked()
                                    {
                                        if let Some((t_idx, kf_frame)) =
                                            studio.animator.selected_keyframe
                                        {
                                            if let Some(kf) = clip_clone
                                                .tracks
                                                .get(t_idx)
                                                .and_then(|tr| {
                                                    tr.keyframes
                                                        .iter()
                                                        .find(|k| k.frame == kf_frame)
                                                })
                                            {
                                                studio.animator.clipboard_keyframe =
                                                    Some(kf.clone());
                                            }
                                        }
                                    }

                                    if pill_btn(ui, icons::CLIPBOARD_PASTE, false, 28.0, 26.0)
                                        .on_hover_text("Paste keyframe at playhead")
                                        .clicked()
                                    {
                                        if let Some(mut kf) =
                                            studio.animator.clipboard_keyframe.clone()
                                        {
                                            let tr_idx = studio
                                                .animator
                                                .selected_track_idx
                                                .unwrap_or(0)
                                                .min(clip_clone.tracks.len().saturating_sub(1));
                                            if let Some(tr) = clip_clone.tracks.get_mut(tr_idx) {
                                                kf.frame = cur_f;
                                                tr.upsert_keyframe(kf);
                                                studio.animator.selected_keyframe =
                                                    Some((tr_idx, cur_f));
                                                clip_modified = true;
                                                pose_needs_eval = true;
                                            }
                                        }
                                    }

                                    let settings_id =
                                        ui.make_persistent_id("bbe_anim_settings_popup");
                                    let gear_btn = pill_btn(ui, icons::SETTINGS, false, 30.0, 26.0)
                                        .on_hover_text("Animation Settings");
                                    if gear_btn.clicked() {
                                        studio.animator.save_as_name_buf = clip_clone.name.clone();
                                        ui.memory_mut(|m| m.toggle_popup(settings_id));
                                    }
                                    egui::popup_below_widget(
                                        ui,
                                        settings_id,
                                        &gear_btn,
                                        PopupCloseBehavior::CloseOnClickOutside,
                                        |ui| {
                                            ui.set_min_width(196.0);
                                            ui.label(
                                                RichText::new("Clip Settings")
                                                    .size(10.5)
                                                    .strong()
                                                    .color(AnimPalette::TEXT_PRIMARY),
                                            );
                                            ui.add_space(4.0);
                                            ui.horizontal(|ui| {
                                                ui.label("FPS:");
                                                let mut fps_i = clip_clone.fps as i32;
                                                if ui
                                                    .add(
                                                        egui::DragValue::new(&mut fps_i)
                                                            .range(12..=120),
                                                    )
                                                    .changed()
                                                {
                                                    clip_clone.fps = fps_i.max(1) as u32;
                                                    clip_clone.duration_secs =
                                                        clip_clone.frame_count as f32
                                                            / (clip_clone.fps as f32);
                                                    clip_modified = true;
                                                }
                                            });
                                            ui.horizontal(|ui| {
                                                ui.label("Frames:");
                                                let mut fc_i = clip_clone.frame_count as i32;
                                                if ui
                                                    .add(
                                                        egui::DragValue::new(&mut fc_i)
                                                            .range(10..=1800),
                                                    )
                                                    .changed()
                                                {
                                                    clip_clone.frame_count = fc_i.max(10) as u32;
                                                    clip_clone.duration_secs =
                                                        clip_clone.frame_count as f32
                                                            / (clip_clone.fps.max(1) as f32);
                                                    studio.animator.view_end_frame =
                                                        clip_clone.frame_count as f32;
                                                    clip_modified = true;
                                                }
                                            });
                                            ui.horizontal(|ui| {
                                                ui.label("Easing:");
                                                egui::ComboBox::from_id_salt("bbe_anim_easing_cb")
                                                    .selected_text(
                                                        studio.animator.default_easing.label(),
                                                    )
                                                    .show_ui(ui, |ui| {
                                                        for e in AnimEasing::ALL {
                                                            ui.selectable_value(
                                                                &mut studio.animator.default_easing,
                                                                e,
                                                                e.label(),
                                                            );
                                                        }
                                                    });
                                            });
                                            ui.separator();
                                            ui.horizontal(|ui| {
                                                ui.add(
                                                    egui::TextEdit::singleline(
                                                        &mut studio.animator.save_as_name_buf,
                                                    )
                                                    .desired_width(110.0)
                                                    .hint_text("Clip name"),
                                                );
                                                if ui.button("Save .anim").clicked() {
                                                    let nm = studio
                                                        .animator
                                                        .save_as_name_buf
                                                        .trim()
                                                        .to_string();
                                                    if !nm.is_empty() {
                                                        clip_clone.name = nm.clone();
                                                        studio.animator.pending_save_named =
                                                            Some(nm);
                                                        clip_modified = true;
                                                    }
                                                }
                                            });
                                        },
                                    );
                                });
                            });
                    });

                let footer_h = 28.0;
                let main_h = (ui.available_height() - footer_h - 6.0).max(72.0);
                let left_col_w = (ui.available_width() * 0.30).clamp(112.0, 168.0);
                let row_h = 28.0;
                let header_h = 26.0;

                Frame::new()
                    .fill(AnimPalette::TIMELINE_BG)
                    .stroke(Stroke::new(1.0_f32, AnimPalette::PANEL_BORDER))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(0))
                    .show(ui, |ui| {
                        let (full_rect, _) = ui.allocate_exact_size(
                            vec2(ui.available_width().max(80.0), main_h),
                            Sense::hover(),
                        );
                        let left_rect = Rect::from_min_max(
                            full_rect.min,
                            pos2(full_rect.left() + left_col_w, full_rect.bottom()),
                        );
                        let right_rect = Rect::from_min_max(
                            pos2(left_rect.right(), full_rect.top()),
                            full_rect.max,
                        );
                        let painter = ui.painter_at(full_rect);

                        painter.line_segment(
                            [pos2(left_rect.right(), full_rect.top()), pos2(left_rect.right(), full_rect.bottom())],
                            Stroke::new(1.0_f32, AnimPalette::PANEL_BORDER),
                        );
                        painter.line_segment(
                            [
                                pos2(full_rect.left(), full_rect.top() + header_h),
                                pos2(full_rect.right(), full_rect.top() + header_h),
                            ],
                            Stroke::new(1.0_f32, AnimPalette::PANEL_BORDER),
                        );

                        painter.text(
                            pos2(left_rect.left() + 10.0, left_rect.top() + header_h * 0.5),
                            Align2::LEFT_CENTER,
                            format!("Joints ({})", clip_clone.tracks.len()),
                            FontId::proportional(11.0),
                            AnimPalette::TEXT_PRIMARY,
                        );

                        let ruler_rect = Rect::from_min_max(
                            right_rect.min,
                            pos2(right_rect.right(), right_rect.top() + header_h),
                        );
                        let view_start = studio.animator.view_start_frame;
                        let view_end = studio.animator.view_end_frame.max(view_start + 1.0);
                        let pad_x = 12.0;
                        let timeline_w = (ruler_rect.width() - pad_x * 2.0).max(20.0);
                        let frame_to_x = |f: f32| -> f32 {
                            ruler_rect.left()
                                + pad_x
                                + ((f - view_start) / (view_end - view_start)) * timeline_w
                        };
                        let x_to_frame = |x: f32| -> f32 {
                            let norm = ((x - (ruler_rect.left() + pad_x)) / timeline_w)
                                .clamp(0.0, 1.0);
                            (view_start + norm * (view_end - view_start))
                                .clamp(0.0, total_frames as f32)
                        };

                        let ruler_resp = ui.interact(
                            ruler_rect,
                            Id::new("bbe_anim_ruler_scrub"),
                            Sense::click_and_drag(),
                        );
                        if ruler_resp.clicked() || ruler_resp.dragged() {
                            if let Some(pos) = ruler_resp.interact_pointer_pos() {
                                studio.animator.playing = false;
                                studio.animator.current_frame = x_to_frame(pos.x).round();
                                pose_needs_eval = true;
                            }
                        }

                        let span = view_end - view_start;
                        let step = if span <= 30.0 {
                            5
                        } else if span <= 120.0 {
                            10
                        } else if span <= 300.0 {
                            25
                        } else {
                            50
                        };
                        let first_tick = ((view_start / step as f32).floor() as i32).max(0) * step;
                        let mut tick = first_tick;
                        while (tick as f32) <= view_end + 0.5 {
                            let tx = frame_to_x(tick as f32);
                            if tx >= ruler_rect.left() + 4.0 && tx <= ruler_rect.right() - 4.0 {
                                painter.line_segment(
                                    [pos2(tx, ruler_rect.bottom() - 6.0), pos2(tx, ruler_rect.bottom())],
                                    Stroke::new(1.0_f32, AnimPalette::TEXT_MUTED),
                                );
                                painter.text(
                                    pos2(tx, ruler_rect.top() + 9.0),
                                    Align2::CENTER_CENTER,
                                    format!("{tick}"),
                                    FontId::proportional(9.5),
                                    AnimPalette::TEXT_MUTED,
                                );
                                painter.line_segment(
                                    [pos2(tx, ruler_rect.bottom()), pos2(tx, full_rect.bottom())],
                                    Stroke::new(1.0_f32, AnimPalette::GRID_LINE),
                                );
                            }
                            tick += step;
                        }

                        let body_rect = Rect::from_min_max(
                            pos2(full_rect.left(), full_rect.top() + header_h),
                            full_rect.max,
                        );

                        if studio.animator.view_mode == AnimatorViewMode::Curves {
                            let curve_bar_h = 22.0;
                            let curve_bar = Rect::from_min_max(
                                pos2(right_rect.left() + 6.0, body_rect.top() + 3.0),
                                pos2(right_rect.right() - 6.0, body_rect.top() + curve_bar_h),
                            );
                            let ch_labels = ["Pos", "Rot", "Scale"];
                            for (ci, clbl) in ch_labels.iter().enumerate() {
                                let bx0 = curve_bar.left() + (ci as f32) * 44.0;
                                let brect = Rect::from_min_max(
                                    pos2(bx0, curve_bar.top()),
                                    pos2(bx0 + 40.0, curve_bar.bottom()),
                                );
                                let active = studio.animator.curves_channel == ci as u8;
                                let resp = ui.interact(
                                    brect,
                                    Id::new(("bbe_anim_curve_ch", ci)),
                                    Sense::click(),
                                );
                                if resp.clicked() {
                                    studio.animator.curves_channel = ci as u8;
                                }
                                painter.rect_filled(
                                    brect,
                                    CornerRadius::same(5),
                                    if active {
                                        AnimPalette::PILL_ACTIVE_BG
                                    } else {
                                        AnimPalette::PILL_BG
                                    },
                                );
                                painter.text(
                                    brect.center(),
                                    Align2::CENTER_CENTER,
                                    *clbl,
                                    FontId::proportional(9.5),
                                    if active {
                                        AnimPalette::PILL_ACTIVE_TEXT
                                    } else {
                                        AnimPalette::PILL_TEXT
                                    },
                                );
                            }
                            let axis_colors = [
                                Color32::from_rgb(224, 108, 117),
                                Color32::from_rgb(152, 195, 121),
                                Color32::from_rgb(97, 175, 239),
                            ];
                            let axis_names = ["X", "Y", "Z"];
                            for ai in 0..3 {
                                let lx = curve_bar.right() - 54.0 + (ai as f32) * 18.0;
                                painter.text(
                                    pos2(lx, curve_bar.center().y),
                                    Align2::LEFT_CENTER,
                                    axis_names[ai],
                                    FontId::proportional(9.5),
                                    axis_colors[ai],
                                );
                            }

                            let curve_area = Rect::from_min_max(
                                pos2(right_rect.left() + pad_x, body_rect.top() + curve_bar_h + 6.0),
                                pos2(right_rect.right() - pad_x, body_rect.bottom() - 10.0),
                            );
                            painter.line_segment(
                                [
                                    pos2(curve_area.left(), curve_area.center().y),
                                    pos2(curve_area.right(), curve_area.center().y),
                                ],
                                Stroke::new(1.0_f32, AnimPalette::GRID_MAJOR),
                            );
                            let tr_idx = studio
                                .animator
                                .selected_track_idx
                                .unwrap_or(0)
                                .min(clip_clone.tracks.len().saturating_sub(1));
                            if let Some(tr) = clip_clone.tracks.get(tr_idx) {
                                let pick_ch = |k: &AnimKeyframeData| -> [f32; 3] {
                                    match studio.animator.curves_channel {
                                        0 => k.position,
                                        1 => k.rotation_deg,
                                        _ => k.scale,
                                    }
                                };
                                let mut max_abs = 1.0_f32;
                                for k in &tr.keyframes {
                                    let v = pick_ch(k);
                                    for c in 0..3 {
                                        max_abs = max_abs.max(v[c].abs());
                                    }
                                }
                                let curve_painter = ui.painter_at(curve_area.expand(6.0));
                                for axis in 0..3 {
                                    let mut pts = Vec::new();
                                    let steps = 64usize;
                                    for s in 0..=steps {
                                        let frac = s as f32 / steps as f32;
                                        let f = view_start + frac * (view_end - view_start);
                                        if let Some((pos, rot, scl)) = tr.sample_at_frame(f) {
                                            let v = match studio.animator.curves_channel {
                                                0 => pos,
                                                1 => rot,
                                                _ => scl,
                                            };
                                            let norm_y = (v[axis] / max_abs).clamp(-1.0, 1.0);
                                            let py = curve_area.center().y
                                                - norm_y * (curve_area.height() * 0.44);
                                            pts.push(pos2(frame_to_x(f), py));
                                        }
                                    }
                                    if pts.len() >= 2 {
                                        curve_painter.add(egui::Shape::line(
                                            pts,
                                            Stroke::new(1.5_f32, axis_colors[axis]),
                                        ));
                                    }
                                }
                                for k in &tr.keyframes {
                                    let kx = frame_to_x(k.frame as f32);
                                    if kx < curve_area.left() - 2.0 || kx > curve_area.right() + 2.0
                                    {
                                        continue;
                                    }
                                    let v = pick_ch(k);
                                    let is_sel =
                                        studio.animator.selected_keyframe == Some((tr_idx, k.frame));
                                    for axis in 0..3 {
                                        let norm_y = (v[axis] / max_abs).clamp(-1.0, 1.0);
                                        let ky = curve_area.center().y
                                            - norm_y * (curve_area.height() * 0.44);
                                        draw_diamond(
                                            &curve_painter,
                                            pos2(kx, ky),
                                            if is_sel { 4.8 } else { 3.8 },
                                            if is_sel {
                                                AnimPalette::DIAMOND_SELECTED
                                            } else {
                                                axis_colors[axis]
                                            },
                                            Stroke::NONE,
                                        );
                                    }
                                }
                            }
                        }

                        let body_left_rect = Rect::from_min_max(
                            pos2(left_rect.left(), body_rect.top()),
                            pos2(left_rect.right(), body_rect.bottom()),
                        );
                        let summary_y = body_rect.top() + row_h * 0.5;
                        let summary_row_rect = Rect::from_min_max(
                            pos2(left_rect.left() + 4.0, body_rect.top() + 2.0),
                            pos2(left_rect.right() - 4.0, body_rect.top() + row_h - 2.0),
                        );
                        painter.rect_filled(
                            summary_row_rect,
                            CornerRadius::same(6),
                            AnimPalette::PILL_BG,
                        );
                        let summary_clip = Rect::from_min_max(
                            pos2(summary_row_rect.left() + 6.0, summary_row_rect.top()),
                            pos2(summary_row_rect.right() - 28.0, summary_row_rect.bottom()),
                        );
                        ui.painter_at(summary_clip).text(
                            pos2(summary_clip.left() + 2.0, summary_y),
                            Align2::LEFT_CENTER,
                            format!("Summary ({rig_name})"),
                            FontId::proportional(10.0),
                            AnimPalette::TEXT_PRIMARY,
                        );

                        let add_track_rect = Rect::from_center_size(
                            pos2(summary_row_rect.right() - 13.0, summary_y),
                            vec2(22.0, 22.0),
                        );
                        let add_track_resp = ui
                            .interact(
                                add_track_rect,
                                Id::new("bbe_anim_add_track_btn"),
                                Sense::click(),
                            )
                            .on_hover_text("Add selected bone or attached prop as track");
                        painter.rect_filled(
                            add_track_rect,
                            CornerRadius::same(5),
                            AnimPalette::BAR_BG,
                        );
                        painter.rect_stroke(
                            add_track_rect,
                            CornerRadius::same(5),
                            Stroke::new(1.0_f32, AnimPalette::PILL_BORDER),
                            StrokeKind::Inside,
                        );
                        painter.text(
                            add_track_rect.center(),
                            Align2::CENTER_CENTER,
                            icons::PLUS,
                            FontId::proportional(10.5),
                            AnimPalette::TEXT_PRIMARY,
                        );
                        if add_track_resp.clicked() {
                            if let Some(sel_id) = studio.selected_node_id {
                                if let Some(n) = studio.scene.node_by_id(sel_id) {
                                    let exists = clip_clone
                                        .tracks
                                        .iter()
                                        .any(|t| t.target_node_id == Some(sel_id));
                                    if !exists {
                                        clip_clone.tracks.push(AnimTrackData {
                                            target_node_id: Some(sel_id),
                                            target_name: n.name.clone(),
                                            keyframes: Vec::new(),
                                            expanded: true,
                                        });
                                        clip_clone.channel_count = clip_clone.tracks.len() as u32;
                                        studio.animator.selected_track_idx =
                                            Some(clip_clone.tracks.len() - 1);
                                        clip_modified = true;
                                    }
                                }
                            }
                        }

                        if studio.animator.view_mode == AnimatorViewMode::DopeSheet {
                            painter.line_segment(
                                [
                                    pos2(right_rect.left(), body_rect.top() + row_h),
                                    pos2(right_rect.right(), body_rect.top() + row_h),
                                ],
                                Stroke::new(1.0_f32, AnimPalette::GRID_LINE),
                            );
                            let mut summary_frames: Vec<u32> = clip_clone
                                .tracks
                                .iter()
                                .flat_map(|t| t.keyframes.iter().map(|k| k.frame))
                                .collect();
                            summary_frames.sort_unstable();
                            summary_frames.dedup();
                            for sf in summary_frames {
                                let sx = frame_to_x(sf as f32);
                                if sx >= right_rect.left() + 4.0 && sx <= right_rect.right() - 4.0 {
                                    draw_diamond(
                                        &painter,
                                        pos2(sx, summary_y),
                                        4.8,
                                        AnimPalette::DIAMOND_IDLE,
                                        Stroke::NONE,
                                    );
                                }
                            }
                        }

                        let mut remove_track_idx: Option<usize> = None;
                        let mut keyframe_move: Option<(usize, u32, u32)> = None;
                        let tracks_top = body_rect.top() + row_h;
                        let tracks_clip_rect = Rect::from_min_max(
                            pos2(full_rect.left(), tracks_top),
                            full_rect.max,
                        );
                        let left_tracks_rect = Rect::from_min_max(
                            pos2(left_rect.left(), tracks_top),
                            pos2(left_rect.right(), body_left_rect.bottom()),
                        );
                        let visible_h = (body_left_rect.bottom() - tracks_top).max(0.0);
                        let total_tracks_h = (clip_clone.tracks.len() as f32) * row_h;
                        let max_scroll_y = (total_tracks_h - visible_h).max(0.0);

                        let hover_pos = ui.ctx().input(|i| i.pointer.hover_pos());
                        if hover_pos.is_some_and(|p| tracks_clip_rect.contains(p)) {
                            let wheel_dy = ui.ctx().input(|i| i.raw_scroll_delta.y);
                            if wheel_dy.abs() > 0.01 {
                                studio.animator.track_scroll_y =
                                    (studio.animator.track_scroll_y - wheel_dy)
                                        .clamp(0.0, max_scroll_y);
                            }
                        }
                        let left_scroll_resp = ui.interact(
                            left_tracks_rect,
                            Id::new("bbe_anim_tracks_vscroll"),
                            Sense::drag(),
                        );
                        if left_scroll_resp.dragged() {
                            studio.animator.track_scroll_y = (studio.animator.track_scroll_y
                                - left_scroll_resp.drag_delta().y)
                                .clamp(0.0, max_scroll_y);
                        }
                        studio.animator.track_scroll_y =
                            studio.animator.track_scroll_y.clamp(0.0, max_scroll_y);

                        let tracks_painter = ui.painter_at(tracks_clip_rect);
                        for (t_idx, tr) in clip_clone.tracks.iter().enumerate() {
                            let y0 = tracks_top + (t_idx as f32) * row_h
                                - studio.animator.track_scroll_y;
                            let y1 = y0 + row_h;
                            if y1 < tracks_top || y0 > body_left_rect.bottom() {
                                continue;
                            }
                            let cy = (y0 + y1) * 0.5;
                            let is_sel_row = studio.animator.selected_track_idx == Some(t_idx);

                            let full_row_rect = Rect::from_min_max(
                                pos2(full_rect.left() + 4.0, y0 + 1.0),
                                pos2(full_rect.right() - 4.0, y1 - 1.0),
                            );
                            if is_sel_row {
                                tracks_painter.rect_filled(
                                    full_row_rect,
                                    CornerRadius::same(5),
                                    AnimPalette::ROW_SELECTED_BG,
                                );
                                tracks_painter.rect_stroke(
                                    full_row_rect,
                                    CornerRadius::same(5),
                                    Stroke::new(1.0_f32, AnimPalette::ROW_SELECTED_BORDER),
                                    StrokeKind::Inside,
                                );
                            }

                            let left_row_rect = Rect::from_min_max(
                                pos2(left_rect.left() + 4.0, y0.max(tracks_top)),
                                pos2(left_rect.right() - 28.0, y1.min(body_left_rect.bottom())),
                            );
                            if left_row_rect.height() >= 6.0 {
                                let row_resp = ui.interact(
                                    left_row_rect,
                                    Id::new(("bbe_anim_track_row", t_idx)),
                                    Sense::click(),
                                );
                                if row_resp.clicked() {
                                    studio.animator.selected_track_idx = Some(t_idx);
                                    if let Some(tid) = tr.target_node_id {
                                        pending_select_node = Some(tid);
                                    }
                                }
                            }

                            let chevron = if t_idx == 0 {
                                format!("{} ", icons::CHEVRON_DOWN)
                            } else {
                                "  ".to_string()
                            };
                            let label_clip = Rect::from_min_max(
                                pos2(left_rect.left() + 6.0, y0.max(tracks_top)),
                                pos2(left_rect.right() - 28.0, y1.min(body_left_rect.bottom())),
                            );
                            if label_clip.height() >= 4.0 && label_clip.width() >= 12.0 {
                                let label_painter = ui.painter_at(label_clip);
                                let font = FontId::proportional(10.0);
                                let full_txt = format!("{chevron}{}", tr.target_name);
                                let avail_w = (label_clip.width() - 4.0).max(12.0);
                                let display_txt = {
                                    let galley = label_painter.layout_no_wrap(
                                        full_txt.clone(),
                                        font.clone(),
                                        AnimPalette::TEXT_PRIMARY,
                                    );
                                    if galley.size().x <= avail_w {
                                        full_txt
                                    } else {
                                        let mut s = full_txt;
                                        while s.chars().count() > 4 {
                                            s.pop();
                                            let cand = format!("{s}…");
                                            let g = label_painter.layout_no_wrap(
                                                cand.clone(),
                                                font.clone(),
                                                AnimPalette::TEXT_PRIMARY,
                                            );
                                            if g.size().x <= avail_w {
                                                s = cand;
                                                break;
                                            }
                                        }
                                        s
                                    }
                                };
                                label_painter.text(
                                    pos2(label_clip.left() + 2.0, cy),
                                    Align2::LEFT_CENTER,
                                    display_txt,
                                    font,
                                    if is_sel_row {
                                        AnimPalette::TEXT_PRIMARY
                                    } else {
                                        AnimPalette::PILL_TEXT
                                    },
                                );
                            }

                            let menu_rect = Rect::from_center_size(
                                pos2(left_rect.right() - 15.0, cy),
                                vec2(24.0, 24.0),
                            )
                            .intersect(left_tracks_rect);
                            if menu_rect.height() >= 8.0 {
                                let menu_resp = ui.interact(
                                    menu_rect,
                                    Id::new(("bbe_anim_track_menu_btn", t_idx)),
                                    Sense::click(),
                                );
                                tracks_painter.text(
                                    pos2(left_rect.right() - 15.0, cy),
                                    Align2::CENTER_CENTER,
                                    "•••",
                                    FontId::proportional(9.5),
                                    AnimPalette::TEXT_MUTED,
                                );
                                let row_popup_id =
                                    ui.make_persistent_id(("bbe_anim_row_pop", t_idx));
                                if menu_resp.clicked() {
                                    studio.animator.selected_track_idx = Some(t_idx);
                                    ui.memory_mut(|m| m.toggle_popup(row_popup_id));
                                }
                                egui::popup_below_widget(
                                    ui,
                                    row_popup_id,
                                    &menu_resp,
                                    PopupCloseBehavior::CloseOnClick,
                                    |ui| {
                                        ui.set_min_width(126.0);
                                        if ui.button("Delete Track").clicked() {
                                            remove_track_idx = Some(t_idx);
                                        }
                                    },
                                );
                            }

                            if studio.animator.view_mode == AnimatorViewMode::DopeSheet {
                                tracks_painter.line_segment(
                                    [pos2(right_rect.left(), y1), pos2(right_rect.right(), y1)],
                                    Stroke::new(1.0_f32, AnimPalette::GRID_LINE),
                                );

                                for kf in &tr.keyframes {
                                    let kx = frame_to_x(kf.frame as f32);
                                    if kx < right_rect.left() + 2.0 || kx > right_rect.right() - 2.0
                                    {
                                        continue;
                                    }
                                    let is_sel_kf = studio.animator.selected_keyframe
                                        == Some((t_idx, kf.frame));
                                    let kf_hit =
                                        Rect::from_center_size(pos2(kx, cy), vec2(24.0, 24.0))
                                            .intersect(tracks_clip_rect);
                                    if kf_hit.height() >= 8.0 {
                                        let kf_resp = ui.interact(
                                            kf_hit,
                                            Id::new(("bbe_anim_kf", t_idx, kf.frame)),
                                            Sense::click_and_drag(),
                                        );
                                        if kf_resp.clicked() {
                                            studio.animator.selected_track_idx = Some(t_idx);
                                            studio.animator.selected_keyframe =
                                                Some((t_idx, kf.frame));
                                            studio.animator.current_frame = kf.frame as f32;
                                            pose_needs_eval = true;
                                        }
                                        if kf_resp.drag_started() {
                                            studio.animator.selected_track_idx = Some(t_idx);
                                            studio.animator.selected_keyframe =
                                                Some((t_idx, kf.frame));
                                            studio.animator.dragging_keyframe =
                                                Some((t_idx, kf.frame));
                                            pushed_undo_for_drag = true;
                                        }
                                        if kf_resp.dragged() {
                                            if let Some(p) = kf_resp.interact_pointer_pos() {
                                                let new_f = x_to_frame(p.x).round() as u32;
                                                if new_f != kf.frame {
                                                    keyframe_move = Some((t_idx, kf.frame, new_f));
                                                }
                                            }
                                        }
                                        if kf_resp.drag_stopped() {
                                            studio.animator.dragging_keyframe = None;
                                        }
                                    }

                                    draw_diamond(
                                        &tracks_painter,
                                        pos2(kx, cy),
                                        if is_sel_kf { 5.4 } else { 4.6 },
                                        if is_sel_kf {
                                            AnimPalette::DIAMOND_SELECTED
                                        } else {
                                            AnimPalette::DIAMOND_IDLE
                                        },
                                        Stroke::NONE,
                                    );
                                }
                            }
                        }

                        if max_scroll_y > 0.5 && visible_h > 12.0 {
                            let thumb_frac = (visible_h / total_tracks_h.max(1.0)).clamp(0.12, 1.0);
                            let thumb_h = (visible_h * thumb_frac).max(16.0);
                            let scroll_frac = studio.animator.track_scroll_y / max_scroll_y;
                            let thumb_y = tracks_top + scroll_frac * (visible_h - thumb_h);
                            let sb_rect = Rect::from_min_max(
                                pos2(left_rect.right() - 4.0, thumb_y + 1.0),
                                pos2(left_rect.right() - 1.5, thumb_y + thumb_h - 1.0),
                            );
                            tracks_painter.rect_filled(
                                sb_rect,
                                CornerRadius::same(2),
                                Color32::from_rgb(76, 82, 98),
                            );
                        }

                        if let Some(rm_idx) = remove_track_idx {
                            if rm_idx < clip_clone.tracks.len() {
                                clip_clone.tracks.remove(rm_idx);
                                clip_clone.channel_count = clip_clone.tracks.len() as u32;
                                studio.animator.selected_keyframe = None;
                                clip_modified = true;
                            }
                        }
                        if let Some((t_idx, old_f, new_f)) = keyframe_move {
                            if let Some(tr) = clip_clone.tracks.get_mut(t_idx) {
                                if let Some(pos_idx) =
                                    tr.keyframes.iter().position(|k| k.frame == old_f)
                                {
                                    let mut kf = tr.keyframes.remove(pos_idx);
                                    kf.frame = new_f;
                                    tr.upsert_keyframe(kf);
                                    studio.animator.selected_keyframe = Some((t_idx, new_f));
                                    studio.animator.current_frame = new_f as f32;
                                    clip_modified = true;
                                    pose_needs_eval = true;
                                }
                            }
                        }

                        let px = frame_to_x(studio.animator.current_frame);
                        if px >= right_rect.left() && px <= right_rect.right() {
                            let tri = vec![
                                pos2(px - 6.0, ruler_rect.top() + 2.0),
                                pos2(px + 6.0, ruler_rect.top() + 2.0),
                                pos2(px, ruler_rect.bottom() - 1.0),
                            ];
                            painter.add(egui::Shape::convex_polygon(
                                tri,
                                AnimPalette::PLAYHEAD,
                                Stroke::NONE,
                            ));
                            painter.line_segment(
                                [pos2(px, ruler_rect.bottom()), pos2(px, full_rect.bottom() - 2.0)],
                                Stroke::new(2.0_f32, AnimPalette::PLAYHEAD),
                            );
                        }
                    });

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let spd_popup_id = ui.make_persistent_id("bbe_anim_speed_popup");
                    let spd_btn = ui.add(
                        Button::new(
                            RichText::new(format!(
                                "{:.2}x {}",
                                studio.animator.speed,
                                icons::CHEVRON_DOWN
                            ))
                            .size(10.0)
                            .color(AnimPalette::PILL_TEXT),
                        )
                        .frame(false),
                    );
                    if spd_btn.clicked() {
                        ui.memory_mut(|m| m.toggle_popup(spd_popup_id));
                    }
                    egui::popup_below_widget(
                        ui,
                        spd_popup_id,
                        &spd_btn,
                        PopupCloseBehavior::CloseOnClick,
                        |ui| {
                            ui.set_min_width(72.0);
                            for s in [0.25_f32, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0] {
                                if ui.button(format!("{s:.2}x")).clicked() {
                                    studio.animator.speed = s;
                                }
                            }
                        },
                    );

                    let badge_txt = if clip_clone.is_temp {
                        "temp .anim".to_string()
                    } else {
                        format!("{}.anim", clip_clone.name)
                    };
                    let bar_w = (ui.available_width() - 86.0).max(60.0);
                    let (bar_rect, bar_resp) =
                        ui.allocate_exact_size(vec2(bar_w, 14.0), Sense::click_and_drag());
                    let bp = ui.painter();
                    bp.rect_filled(bar_rect, CornerRadius::same(7), AnimPalette::BAR_BG);
                    bp.rect_stroke(
                        bar_rect,
                        CornerRadius::same(7),
                        Stroke::new(1.0_f32, AnimPalette::PILL_BORDER),
                        StrokeKind::Inside,
                    );
                    let total_f = total_frames as f32;
                    let norm_l = (studio.animator.view_start_frame / total_f).clamp(0.0, 0.9);
                    let norm_r = (studio.animator.view_end_frame / total_f).clamp(norm_l + 0.1, 1.0);
                    let thumb = Rect::from_min_max(
                        pos2(
                            bar_rect.left() + 2.0 + norm_l * (bar_rect.width() - 4.0),
                            bar_rect.top() + 2.0,
                        ),
                        pos2(
                            bar_rect.left() + 2.0 + norm_r * (bar_rect.width() - 4.0),
                            bar_rect.bottom() - 2.0,
                        ),
                    );
                    bp.rect_filled(
                        thumb,
                        CornerRadius::same(5),
                        Color32::from_rgb(48, 52, 64),
                    );
                    if bar_resp.dragged() {
                        let dx_frames = (bar_resp.drag_delta().x / bar_rect.width().max(1.0)) * total_f;
                        let span = studio.animator.view_end_frame - studio.animator.view_start_frame;
                        let ns = (studio.animator.view_start_frame + dx_frames)
                            .clamp(0.0, (total_f - span).max(0.0));
                        studio.animator.view_start_frame = ns;
                        studio.animator.view_end_frame = (ns + span).min(total_f);
                    }

                    ui.label(
                        RichText::new(badge_txt)
                            .size(9.5)
                            .color(AnimPalette::TEXT_MUTED),
                    );
                });

                if studio.animator.rename_clip_open {
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Rename:")
                                .size(10.0)
                                .color(AnimPalette::TEXT_MUTED),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut studio.animator.rename_clip_buf)
                                .desired_width(140.0),
                        );
                        if pill_btn(ui, "Apply", true, 48.0, 22.0).clicked() {
                            let trimmed = studio.animator.rename_clip_buf.trim().to_string();
                            if !trimmed.is_empty() {
                                pending_rename_clip = Some(trimmed);
                            }
                            studio.animator.rename_clip_open = false;
                        }
                        if pill_btn(ui, "Cancel", false, 48.0, 22.0).clicked() {
                            studio.animator.rename_clip_open = false;
                        }
                    });
                }

                if pushed_undo_for_drag || (clip_modified && studio.animator.dragging_keyframe.is_none()) {
                    studio.push_undo();
                }

                if clip_modified {
                    if let Some(player) = studio.scene.node_by_id_mut(player_id) {
                        if let Some(slot) = player.animation_player.clips.get_mut(active_clip_idx) {
                            *slot = clip_clone.clone();
                        }
                        player.animation_player.active_clip = clip_clone.name.clone();
                    }
                    studio.animator.pending_save_temp = true;
                    studio.dirty = true;
                    studio.bump_scene_revision();
                }

                if let Some((part_id, bone_id, snap)) = pending_attach_part {
                    studio.push_undo();
                    if studio.scene.attach_node_to_bone(part_id, bone_id, snap) {
                        studio.scene.select_node(Some(part_id));
                        studio.selected_node_id = Some(part_id);
                        studio.dirty = true;
                        studio.bump_scene_revision();
                        let mode = if snap { "snapped to grip" } else { "kept world pose" };
                        studio.log_info(format!("BludosMate attached part #{part_id} to bone #{bone_id} ({mode})"));
                    }
                }

                if let Some(part_id) = pending_detach_part {
                    studio.push_undo();
                    if let Some(env_id) = studio
                        .scene
                        .nodes
                        .iter()
                        .find(|n| n.kind == NodeKind::Environment)
                        .map(|n| n.id)
                    {
                        if studio.scene.reparent_node(part_id, env_id) {
                            studio.dirty = true;
                            studio.bump_scene_revision();
                            studio.log_info(format!("BludosMate detached part #{part_id}"));
                        }
                    }
                }

                if let Some(part_id) = pending_key_part {
                    if let Some(pnode) = studio.scene.node_by_id(part_id).cloned() {
                        studio.push_undo();
                        if let Some(player) = studio.scene.node_by_id_mut(player_id) {
                            if let Some(slot) = player.animation_player.clips.get_mut(active_clip_idx) {
                                let track_idx = if let Some(ti) = slot
                                    .tracks
                                    .iter()
                                    .position(|t| t.target_node_id == Some(part_id))
                                {
                                    ti
                                } else {
                                    slot.tracks.push(AnimTrackData {
                                        target_node_id: Some(part_id),
                                        target_name: pnode.name.clone(),
                                        keyframes: Vec::new(),
                                        expanded: true,
                                    });
                                    slot.channel_count = slot.tracks.len() as u32;
                                    slot.tracks.len() - 1
                                };
                                let kf = AnimKeyframeData {
                                    frame: cur_f,
                                    position: pnode.transform.position,
                                    rotation_deg: pnode.transform.rotation_deg,
                                    scale: pnode.transform.scale,
                                    easing: AnimEasing::Linear,
                    ..Default::default()
                };
                                let tr = &mut slot.tracks[track_idx];
                                if let Some(ex) = tr.keyframes.iter_mut().find(|k| k.frame == cur_f) {
                                    *ex = kf;
                                } else {
                                    tr.keyframes.push(kf);
                                    tr.keyframes.sort_by_key(|k| k.frame);
                                }
                            }
                        }
                        studio.animator.pending_save_temp = true;
                        studio.dirty = true;
                        studio.bump_scene_revision();
                    }
                }

                if let Some(new_name) = pending_rename_clip {
                    studio.push_undo();
                    if let Some(player) = studio.scene.node_by_id_mut(player_id) {
                        if let Some(slot) = player.animation_player.clips.get_mut(active_clip_idx) {
                            slot.name = new_name.clone();
                        }
                        player.animation_player.active_clip = new_name.clone();
                        studio.animator.pending_save_temp = true;
                        studio.dirty = true;
                        studio.bump_scene_revision();
                        studio.log_info(format!("Renamed animation clip to '{new_name}'"));
                    }
                }

                if let Some(anim_path) = pending_load_anim_path {
                    match AnimationClipEntry::load_anim_file(&anim_path) {
                        Ok(mut loaded) => {
                            studio.push_undo();
                            if loaded.id.trim().is_empty() {
                                loaded.id = studio.scene.generate_unique_anim_id();
                            }
                            let loaded_name = loaded.name.clone();
                            if let Some(player) = studio.scene.node_by_id_mut(player_id) {
                                if let Some(existing) = player
                                    .animation_player
                                    .clips
                                    .iter_mut()
                                    .find(|c| c.name == loaded_name)
                                {
                                    *existing = loaded;
                                } else {
                                    player.animation_player.clips.push(loaded);
                                }
                                player.animation_player.active_clip = loaded_name.clone();
                                studio.animator.current_frame = 0.0;
                                studio.animator.selected_keyframe = None;
                                studio.dirty = true;
                                studio.bump_scene_revision();
                                pose_needs_eval = true;
                                studio.log_info(format!("Loaded animation '{loaded_name}'"));
                            }
                        }
                        Err(err) => {
                            studio.log_error(format!("Failed to load .anim: {err}"));
                        }
                    }
                }

                if pending_new_clip {
                    studio.push_undo();
                    let new_id = studio.scene.generate_unique_anim_id();
                    if let Some(player) = studio.scene.node_by_id_mut(player_id) {
                        let n_idx = player.animation_player.clips.len() + 1;
                        let nm = format!("Clip_{n_idx}");
                        let clip = AnimationClipEntry::new_empty(new_id.clone(), &nm);
                        player.animation_player.active_clip = nm.clone();
                        player.animation_player.clips.push(clip);
                        studio.animator.current_frame = 0.0;
                        studio.animator.selected_keyframe = None;
                        studio.animator.pending_save_temp = true;
                        studio.dirty = true;
                        studio.log_info(format!("Created animation '{nm}' ({new_id})"));
                    }
                }
                if let Some(target_clip) = pending_switch_clip {
                    if let Some(player) = studio.scene.node_by_id_mut(player_id) {
                        let prev = player.animation_player.active_clip.clone();
                        let blend = player.animation_player.blend_time;
                        if studio.animator.playing && prev != target_clip && blend > 1e-4 {
                            let prev_frame = studio.animator.current_frame;
                            studio.animator.start_crossfade(prev, prev_frame, blend);
                        } else if prev != target_clip {
                            studio.animator.clear_crossfade();
                        }
                        player.animation_player.active_clip = target_clip;
                        studio.animator.current_frame = 0.0;
                        studio.animator.selected_keyframe = None;
                        pose_needs_eval = true;
                    }
                }
                if pending_delete_clip {
                    studio.push_undo();
                    let del_id = clip_clone.id.clone();
                    if let Some(player) = studio.scene.node_by_id_mut(player_id) {
                        player.animation_player.clips.retain(|c| c.id != del_id);
                        player.animation_player.active_clip = player
                            .animation_player
                            .clips
                            .first()
                            .map(|c| c.name.clone())
                            .unwrap_or_default();
                        studio.animator.current_frame = 0.0;
                        studio.animator.selected_keyframe = None;
                        studio.dirty = true;
                        studio.log_info(format!(
                            "Deleted animation clip ({del_id}); ID permanently retired"
                        ));
                    }
                }
                if pending_undo {
                    studio.undo();
                }
                if pending_redo {
                    studio.redo();
                }
                if let Some(sel_id) = pending_select_node {
                    studio.scene.select_node(Some(sel_id));
                    studio.selected_node_id = Some(sel_id);
                }
                if pose_needs_eval {
                    apply_animator_pose_to_scene(studio);
                }
            });
    });
}
