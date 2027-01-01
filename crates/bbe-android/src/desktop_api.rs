use std::path::PathBuf;

pub fn boot(storage_root: PathBuf, config_dir: PathBuf, crash_dir: PathBuf) {
    crate::studio_host::desktop_boot(storage_root, config_dir, crash_dir);
}

pub fn open_project(name: &str) -> bool {
    crate::studio_host::desktop_open_project(name)
}

pub fn start_playtest() -> bool {
    crate::studio_host::desktop_start_playtest()
}

pub fn set_standalone_pak(pak_path: PathBuf) {
    crate::studio_host::desktop_set_standalone_pak(pak_path);
}

pub fn attach_window(
    display_handle: bbe_renderer::RawDisplayHandle,
    window_handle: bbe_renderer::RawWindowHandle,
    width: u32,
    height: u32,
    scale: f32,
) -> Result<(), String> {
    crate::studio_host::desktop_attach_window(display_handle, window_handle, width, height, scale)
}

pub fn resize(width: u32, height: u32, scale: f32) {
    crate::studio_host::desktop_resize(width, height, scale);
}

pub fn detach() {
    crate::studio_host::desktop_detach();
}

pub fn render(frame_time_nanos: i64) -> i32 {
    crate::studio_host::desktop_render(frame_time_nanos)
}

pub fn mouse_hover(x_px: f32, y_px: f32, button_state: i32) {
    crate::studio_host::desktop_push_mouse_hover(x_px, y_px, button_state);
}

pub fn mouse_button(x_px: f32, y_px: f32, button: i32, pressed: bool, button_state: i32) {
    crate::studio_host::desktop_push_mouse_button(x_px, y_px, button, pressed, button_state);
}

pub fn mouse_relative(dx: f32, dy: f32, button_state: i32) {
    crate::studio_host::desktop_push_mouse_relative(dx, dy, button_state);
}

pub fn mouse_scroll(hscroll: f32, vscroll: f32, x_px: f32, y_px: f32) {
    crate::studio_host::desktop_push_mouse_scroll(hscroll, vscroll, x_px, y_px);
}

pub fn key(android_key_code: i32, pressed: bool, meta_state: i32) {
    crate::studio_host::desktop_push_key(android_key_code, pressed, meta_state);
}

pub fn text(input: String) {
    crate::studio_host::desktop_push_text(input);
}

pub fn focus_lost() {
    crate::studio_host::desktop_focus_lost();
}

pub fn cursor_left() {
    crate::studio_host::desktop_cursor_left();
}

pub fn back() -> bool {
    crate::studio_host::desktop_back()
}

pub fn render_audio_i16(output: &mut [i16]) -> usize {
    crate::audio_bridge::render_native_pcm_i16(output)
}

pub fn stop_audio() {
    crate::audio_bridge::stop_all_native_audio();
}

pub const FRAME_STATUS_WANTS_KEYBOARD: i32 = crate::frame_status::FRAME_STATUS_WANTS_KEYBOARD;
pub const FRAME_STATUS_SHOULD_STOP_AUDIO: i32 = crate::frame_status::FRAME_STATUS_SHOULD_STOP_AUDIO;
pub const FRAME_STATUS_PLAYTEST_RUNNING: i32 = crate::frame_status::FRAME_STATUS_PLAYTEST_RUNNING;
pub const FRAME_STATUS_WANTS_POINTER_CAPTURE: i32 =
    crate::frame_status::FRAME_STATUS_WANTS_POINTER_CAPTURE;
