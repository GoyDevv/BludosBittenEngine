use serde::{Deserialize, Serialize};

#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug, Serialize, Deserialize)]
pub enum TouchActionId {
    Interact,
    GrabDrop,
    Throw,
    Jump,
    Crouch,
    Sprint,
    PrimaryTool,
    PushToTalk,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum CrosshairMode {
    Default,
    CanInteract,
    HoldingProp,
    CanClimb,
}

#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct SafeAreaInsets {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TouchButtonSlot {
    pub action: TouchActionId,
    pub label: String,
    /// Normalized screen center in `[0.0, 1.0]`.
    pub norm_x: f32,
    pub norm_y: f32,
    /// Radius in logical dp.
    pub radius_dp: f32,
    pub visible: bool,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MobileHudState {
    pub crosshair: CrosshairMode,
    pub prompt_text: Option<String>,
    pub voice_transmitting: bool,
    pub buttons: Vec<TouchButtonSlot>,
}

impl MobileHudState {
    /// Builds a mobile-ergonomic right-thumb action cluster respecting notch/gesture safe areas.
    pub fn default_landscape(insets: SafeAreaInsets, viewport_w_dp: f32, viewport_h_dp: f32) -> Self {
        let w = viewport_w_dp.max(320.0);
        let h = viewport_h_dp.max(240.0);
        let right_margin = (insets.right + 28.0) / w;
        let bottom_margin = (insets.bottom + 28.0) / h;
        let rx = (1.0 - right_margin).clamp(0.70, 0.94);
        let by = (1.0 - bottom_margin).clamp(0.65, 0.90);

        Self {
            crosshair: CrosshairMode::Default,
            prompt_text: None,
            voice_transmitting: false,
            buttons: vec![
                TouchButtonSlot {
                    action: TouchActionId::Interact,
                    label: "Use".to_string(),
                    norm_x: rx - 0.11,
                    norm_y: by - 0.10,
                    radius_dp: 34.0,
                    visible: true,
                    enabled: true,
                },
                TouchButtonSlot {
                    action: TouchActionId::GrabDrop,
                    label: "Grab".to_string(),
                    norm_x: rx,
                    norm_y: by - 0.22,
                    radius_dp: 32.0,
                    visible: true,
                    enabled: true,
                },
                TouchButtonSlot {
                    action: TouchActionId::Jump,
                    label: "Jump".to_string(),
                    norm_x: rx,
                    norm_y: by,
                    radius_dp: 34.0,
                    visible: true,
                    enabled: true,
                },
                TouchButtonSlot {
                    action: TouchActionId::Crouch,
                    label: "Crouch".to_string(),
                    norm_x: rx - 0.12,
                    norm_y: by + 0.04,
                    radius_dp: 28.0,
                    visible: true,
                    enabled: true,
                },
                TouchButtonSlot {
                    action: TouchActionId::PrimaryTool,
                    label: "Tool".to_string(),
                    norm_x: rx - 0.09,
                    norm_y: by - 0.30,
                    radius_dp: 28.0,
                    visible: true,
                    enabled: true,
                },
                TouchButtonSlot {
                    action: TouchActionId::PushToTalk,
                    label: "Mic".to_string(),
                    norm_x: ((insets.left + 44.0) / w).clamp(0.05, 0.20),
                    norm_y: 0.24,
                    radius_dp: 26.0,
                    visible: true,
                    enabled: true,
                },
            ],
        }
    }

    /// Hit-tests a touch point in logical dp against all visible enabled buttons.
    pub fn hit_test_dp(
        &self,
        touch_x_dp: f32,
        touch_y_dp: f32,
        viewport_w_dp: f32,
        viewport_h_dp: f32,
    ) -> Option<TouchActionId> {
        let mut best: Option<(TouchActionId, f32)> = None;
        for btn in &self.buttons {
            if !btn.visible || !btn.enabled {
                continue;
            }
            let cx = btn.norm_x * viewport_w_dp;
            let cy = btn.norm_y * viewport_h_dp;
            let dx = touch_x_dp - cx;
            let dy = touch_y_dp - cy;
            let dist_sq = dx * dx + dy * dy;
            let hit_r = btn.radius_dp * 1.15;
            if dist_sq <= hit_r * hit_r {
                if best.is_none_or(|(_, d)| dist_sq < d) {
                    best = Some((btn.action, dist_sq));
                }
            }
        }
        best.map(|(a, _)| a)
    }

    pub fn set_context_prompt(&mut self, crosshair: CrosshairMode, prompt: Option<impl Into<String>>) {
        self.crosshair = crosshair;
        self.prompt_text = prompt.map(Into::into);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mobile_hud_safe_area_hit_tests_action_buttons_cleanly() {
        let insets = SafeAreaInsets {
            left: 24.0,
            top: 0.0,
            right: 24.0,
            bottom: 16.0,
        };
        let mut hud = MobileHudState::default_landscape(insets, 800.0, 360.0);
        hud.set_context_prompt(CrosshairMode::CanClimb, Some("Climb Up"));
        assert_eq!(hud.crosshair, CrosshairMode::CanClimb);
        assert_eq!(hud.prompt_text.as_deref(), Some("Climb Up"));

        let jump = hud
            .buttons
            .iter()
            .find(|b| b.action == TouchActionId::Jump)
            .unwrap();
        let hit = hud.hit_test_dp(jump.norm_x * 800.0, jump.norm_y * 360.0, 800.0, 360.0);
        assert_eq!(hit, Some(TouchActionId::Jump));

        // Center of screen shouldn't hit any touch button.
        assert_eq!(hud.hit_test_dp(400.0, 180.0, 800.0, 360.0), None);
    }
}
