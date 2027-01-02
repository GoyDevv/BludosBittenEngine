use crate::export::{
    export_android_apk_from_template, export_android_apk_from_template_signed,
    export_android_gradle_project, export_linux_bundle_from_template, export_project_bbpak_with_options,
    export_windows_bundle_from_template, infer_asset_kind, parse_zip_named_entries,
    zip_store_named_files, ExportBuildSpec, ExportManifestOptions, ExportTarget, ExtraPakAsset,
    PlatformExportReport,
};
use crate::signing::default_external_key_vault_dir;
use bbe_assets::AssetKind;
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const ANDROID_TEMPLATE_FAT: &str = "bbe-android-template.apk";
pub const ANDROID_TEMPLATE_ARM64: &str = "bbe-android-template-arm64-v8a.apk";
pub const ANDROID_TEMPLATE_ARMV7: &str = "bbe-android-template-armeabi-v7a.apk";
pub const ANDROID_TEMPLATE_X86_64: &str = "bbe-android-template-x86_64.apk";
pub const WINDOWS_TEMPLATE: &str = "bbe-windows-template.exe";
pub const LINUX_TEMPLATE: &str = "bbe-linux-template";
pub const TEMPLATE_MANIFEST: &str = "bbe-templates.json";
pub const GITHUB_RELEASE_BASE: &str =
    "https://github.com/GoyDevv/BludosBittenEngine/releases/download";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameExportPlatform {
    Android,
    Windows,
    Linux,
    Bbpak,
}

impl GameExportPlatform {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "android" | "apk" | "android-apk" => Ok(Self::Android),
            "windows" | "win" | "exe" | "win64" => Ok(Self::Windows),
            "linux" | "linux64" | "tar" | "targz" => Ok(Self::Linux),
            "bbpak" | "pak" => Ok(Self::Bbpak),
            other => Err(format!(
                "unknown export platform '{other}': use android, windows, linux, or bbpak"
            )),
        }
    }

    pub fn as_cli_name(self) -> &'static str {
        match self {
            Self::Android => "android",
            Self::Windows => "windows",
            Self::Linux => "linux",
            Self::Bbpak => "bbpak",
        }
    }

    pub fn template_file_name(self) -> Option<&'static str> {
        match self {
            Self::Android => Some(ANDROID_TEMPLATE_FAT),
            Self::Windows => Some(WINDOWS_TEMPLATE),
            Self::Linux => Some(LINUX_TEMPLATE),
            Self::Bbpak => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateManifest {
    pub engine_version: String,
    pub templates: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct GameExportRequest {
    pub platform: GameExportPlatform,
    pub project_dir: PathBuf,
    pub output_path: PathBuf,
    pub templates_dir: Option<PathBuf>,
    pub template_override: Option<PathBuf>,
    pub android_abi: Option<String>,
    pub use_gradle: bool,
    pub signing_mode: SigningMode,
    pub keystore_path: Option<PathBuf>,
    pub keystore_alias: Option<String>,
    pub allow_download: bool,
    pub force_template_version: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SigningMode {
    Debug,
    Project,
    Keystore,
}

impl SigningMode {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "debug" => Ok(Self::Debug),
            "project" | "unique" => Ok(Self::Project),
            "keystore" | "release" | "user" => Ok(Self::Keystore),
            other => Err(format!(
                "unknown signing mode '{other}': use debug, project, or keystore"
            )),
        }
    }
}

#[derive(Clone, Debug)]
pub struct GameExportResult {
    pub platform: GameExportPlatform,
    pub output_path: PathBuf,
    pub pak_bytes: usize,
    pub total_bytes: u64,
    pub signing_fingerprint: Option<String>,
    pub message: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct DiskProjectSettings {
    #[serde(default)]
    app_name: String,
    #[serde(default)]
    package_id: String,
    #[serde(default)]
    version_code: u32,
    #[serde(default)]
    version_name: String,
    #[serde(default)]
    orientation: String,
    #[serde(default)]
    renderer_preference: String,
    #[serde(default)]
    target_fps: u32,
    #[serde(default)]
    android_permissions: Vec<String>,
    #[serde(default)]
    export_use_gradle: bool,
    #[serde(default)]
    custom_icon_path: String,
    #[serde(default)]
    android_template_path: String,
    #[serde(default)]
    windows_template_path: String,
    #[serde(default)]
    linux_template_path: String,
    #[serde(default)]
    export_signing: String,
    #[serde(default)]
    keystore_path: String,
    #[serde(default)]
    keystore_alias: String,
    #[serde(default)]
    android_abi: String,
}

pub fn default_templates_dir() -> PathBuf {
    if let Ok(dir) = env::var("BBE_TEMPLATES_DIR") {
        let p = PathBuf::from(dir);
        if !p.as_os_str().is_empty() {
            return p;
        }
    }
    if let Ok(exe) = env::current_exe()
        && let Some(parent) = exe.parent()
    {
        let beside = parent.join("templates");
        if beside.is_dir() {
            return beside;
        }
        let share = parent.join("share").join("bbe").join("templates");
        if share.is_dir() {
            return share;
        }
    }
    if let Ok(home) = env::var("HOME") {
        return PathBuf::from(home)
            .join(".local/share/BludosBittenEngine")
            .join("templates");
    }
    if let Ok(appdata) = env::var("APPDATA") {
        return PathBuf::from(appdata)
            .join("BludosBittenEngine")
            .join("templates");
    }
    env::temp_dir().join("BludosBittenEngine").join("templates")
}

pub fn bundled_template_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(dir) = env::var("BBE_BUNDLED_TEMPLATES") {
        dirs.push(PathBuf::from(dir));
    }
    if let Ok(exe) = env::current_exe()
        && let Some(parent) = exe.parent()
    {
        dirs.push(parent.join("templates"));
        dirs.push(parent.join("share").join("bbe").join("templates"));
        dirs.push(parent.to_path_buf());
    }
    dirs
}

pub fn install_bundled_templates(dest_dir: &Path) -> Result<usize, String> {
    fs::create_dir_all(dest_dir).map_err(|e| format!("failed to create templates dir: {e}"))?;
    let mut copied = 0usize;
    for src_dir in bundled_template_search_dirs() {
        if !src_dir.is_dir() {
            continue;
        }
        let entries = match fs::read_dir(&src_dir) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !is_template_file_name(name) {
                continue;
            }
            let dest = dest_dir.join(name);
            if dest.is_file() {
                continue;
            }
            fs::copy(&path, &dest).map_err(|e| {
                format!(
                    "failed to install bundled template '{}': {e}",
                    path.display()
                )
            })?;
            copied += 1;
        }
    }
    Ok(copied)
}

fn is_template_file_name(name: &str) -> bool {
    matches!(
        name,
        ANDROID_TEMPLATE_FAT
            | ANDROID_TEMPLATE_ARM64
            | ANDROID_TEMPLATE_ARMV7
            | ANDROID_TEMPLATE_X86_64
            | WINDOWS_TEMPLATE
            | LINUX_TEMPLATE
            | TEMPLATE_MANIFEST
    )
}

pub fn android_template_name_for_abi(abi: Option<&str>) -> &'static str {
    match abi.map(str::trim).filter(|s| !s.is_empty()) {
        Some("arm64-v8a") | Some("arm64") => ANDROID_TEMPLATE_ARM64,
        Some("armeabi-v7a") | Some("armv7") => ANDROID_TEMPLATE_ARMV7,
        Some("x86_64") => ANDROID_TEMPLATE_X86_64,
        _ => ANDROID_TEMPLATE_FAT,
    }
}

pub fn resolve_template(
    platform: GameExportPlatform,
    templates_dir: &Path,
    override_path: Option<&Path>,
    android_abi: Option<&str>,
    allow_download: bool,
    force_version: bool,
) -> Result<PathBuf, String> {
    if platform == GameExportPlatform::Bbpak {
        return Ok(PathBuf::new());
    }
    if let Some(path) = override_path
        && path.is_file()
    {
        check_template_version(templates_dir, force_version)?;
        return Ok(path.to_path_buf());
    }
    let file_name = if platform == GameExportPlatform::Android {
        android_template_name_for_abi(android_abi)
    } else {
        platform
            .template_file_name()
            .ok_or_else(|| "platform has no template".to_string())?
    };
    let candidate = templates_dir.join(file_name);
    if candidate.is_file() {
        check_template_version(templates_dir, force_version)?;
        return Ok(candidate);
    }
    if platform == GameExportPlatform::Android && file_name != ANDROID_TEMPLATE_FAT {
        let fat = templates_dir.join(ANDROID_TEMPLATE_FAT);
        if fat.is_file() {
            check_template_version(templates_dir, force_version)?;
            return Ok(fat);
        }
    }
    for dir in bundled_template_search_dirs() {
        let bundled = dir.join(file_name);
        if bundled.is_file() {
            let dest = templates_dir.join(file_name);
            let _ = fs::create_dir_all(templates_dir);
            let _ = fs::copy(&bundled, &dest);
            if dest.is_file() {
                check_template_version(templates_dir, force_version)?;
                return Ok(dest);
            }
            return Ok(bundled);
        }
    }
    if allow_download {
        download_template(file_name, templates_dir)?;
        let downloaded = templates_dir.join(file_name);
        if downloaded.is_file() {
            check_template_version(templates_dir, force_version)?;
            return Ok(downloaded);
        }
    }
    Err(format!(
        "export template '{file_name}' was not found in '{}'. Bundle templates with the editor, copy them into the templates folder, or download matching GitHub Release assets for engine {ENGINE_VERSION}.",
        templates_dir.display()
    ))
}

fn check_template_version(templates_dir: &Path, force: bool) -> Result<(), String> {
    let path = templates_dir.join(TEMPLATE_MANIFEST);
    if !path.is_file() {
        return Ok(());
    }
    let raw = fs::read_to_string(&path)
        .map_err(|e| format!("failed to read template manifest: {e}"))?;
    let manifest: TemplateManifest = serde_json::from_str(&raw)
        .map_err(|e| format!("invalid template manifest: {e}"))?;
    if manifest.engine_version != ENGINE_VERSION && !force {
        return Err(format!(
            "template version {} does not match engine {ENGINE_VERSION}. Download matching templates or pass --force-templates.",
            manifest.engine_version
        ));
    }
    Ok(())
}

pub fn template_release_base() -> String {
    env::var("BBE_TEMPLATE_RELEASE_BASE")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| GITHUB_RELEASE_BASE.to_string())
}

pub fn template_download_urls(file_name: &str) -> Vec<String> {
    let base = template_release_base();
    vec![
        format!("{base}/v{ENGINE_VERSION}/{file_name}"),
        format!("{base}/{ENGINE_VERSION}/{file_name}"),
    ]
}

pub fn download_template(file_name: &str, dest_dir: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(dest_dir).map_err(|e| format!("failed to create templates dir: {e}"))?;
    let dest = dest_dir.join(file_name);
    let tmp = dest_dir.join(format!("{file_name}.part.{}", std::process::id()));
    let urls = template_download_urls(file_name);
    let mut last_err = String::from("no download tool available");
    for url in urls {
        let _ = fs::remove_file(&tmp);
        match download_url(&url, &tmp) {
            Ok(()) if tmp.is_file() && fs::metadata(&tmp).map(|m| m.len() > 0).unwrap_or(false) => {
                if let Err(err) = fs::rename(&tmp, &dest) {
                    let _ = fs::remove_file(&tmp);
                    last_err = format!("failed to finalize template download: {err}");
                } else {
                    return Ok(dest);
                }
            }
            Ok(()) => {
                let _ = fs::remove_file(&tmp);
                last_err = format!("download produced an empty file for {url}");
            }
            Err(err) => {
                let _ = fs::remove_file(&tmp);
                last_err = err;
            }
        }
    }
    Err(format!(
        "failed to download template '{file_name}' for engine {ENGINE_VERSION}: {last_err}"
    ))
}

pub fn dry_run_template_download(file_name: &str) -> String {
    template_download_urls(file_name).join("\n")
}

fn download_url(url: &str, dest: &Path) -> Result<(), String> {
    let curl = Command::new("curl")
        .args(["-fsSL", "--retry", "3", "-o"])
        .arg(dest)
        .arg(url)
        .status();
    match curl {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("curl exited with {status} for {url}")),
        Err(_) => {
            let wget = Command::new("wget")
                .args(["-q", "-O"])
                .arg(dest)
                .arg(url)
                .status();
            match wget {
                Ok(status) if status.success() => Ok(()),
                Ok(status) => Err(format!("wget exited with {status} for {url}")),
                Err(err) => Err(format!("curl/wget unavailable: {err}")),
            }
        }
    }
}

pub fn pack_project_dir(project_dir: &Path) -> Result<(Vec<u8>, DiskExportIdentity), String> {
    if !project_dir.is_dir() {
        return Err(format!(
            "project directory '{}' does not exist",
            project_dir.display()
        ));
    }
    let settings = load_disk_settings(project_dir);
    let identity = identity_from_settings(project_dir, &settings);
    let (scene_json, main_script) = load_main_scene(project_dir)?;
    let extra = collect_project_assets(project_dir)?;
    let config = crate::export::ExportConfig {
        app_name: identity.app_name.clone(),
        package_id: identity.package_id.clone(),
        version_name: identity.version_name.clone(),
        target_abis: vec![
            "arm64-v8a".to_string(),
            "armeabi-v7a".to_string(),
            "x86_64".to_string(),
        ],
    };
    let options = ExportManifestOptions {
        orientation: Some(identity.orientation.clone()),
        renderer_preference: Some(identity.renderer_preference.clone()),
        target_fps: Some(identity.target_fps),
    };
    let (bytes, _) = export_project_bbpak_with_options(
        &config,
        &scene_json,
        &main_script,
        &extra,
        &options,
    )
    .map_err(|e| e.to_string())?;
    Ok((bytes, identity))
}

#[derive(Clone, Debug)]
pub struct DiskExportIdentity {
    pub app_name: String,
    pub package_id: String,
    pub version_code: u32,
    pub version_name: String,
    pub orientation: String,
    pub renderer_preference: String,
    pub target_fps: u32,
    pub permissions: Vec<String>,
    pub use_gradle: bool,
    pub custom_icon_path: Option<String>,
    pub android_template_path: String,
    pub windows_template_path: String,
    pub linux_template_path: String,
    pub signing_mode: SigningMode,
    pub keystore_path: Option<PathBuf>,
    pub keystore_alias: Option<String>,
    pub android_abi: Option<String>,
}

fn load_disk_settings(project_dir: &Path) -> DiskProjectSettings {
    let path = project_dir.join("project.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn identity_from_settings(project_dir: &Path, settings: &DiskProjectSettings) -> DiskExportIdentity {
    let folder_name = project_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("BbeGame");
    let app_name = if settings.app_name.trim().is_empty() {
        folder_name.to_string()
    } else {
        settings.app_name.trim().to_string()
    };
    let package_id = if settings.package_id.trim().is_empty() {
        format!(
            "com.bbe.{}",
            app_name
                .to_ascii_lowercase()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
        )
    } else {
        settings.package_id.trim().to_string()
    };
    let icon = resolve_icon_path(project_dir, &settings.custom_icon_path);
    DiskExportIdentity {
        app_name,
        package_id,
        version_code: settings.version_code.max(1),
        version_name: if settings.version_name.trim().is_empty() {
            "1.0.0".to_string()
        } else {
            settings.version_name.trim().to_string()
        },
        orientation: if settings.orientation.trim().is_empty() {
            "Landscape".to_string()
        } else {
            settings.orientation.clone()
        },
        renderer_preference: if settings.renderer_preference.trim().is_empty() {
            "Vulkan".to_string()
        } else {
            settings.renderer_preference.clone()
        },
        target_fps: if settings.target_fps == 0 {
            60
        } else {
            settings.target_fps
        },
        permissions: if settings.android_permissions.is_empty() {
            vec![
                "android.permission.INTERNET".to_string(),
                "android.permission.ACCESS_NETWORK_STATE".to_string(),
                "android.permission.VIBRATE".to_string(),
            ]
        } else {
            settings.android_permissions.clone()
        },
        use_gradle: settings.export_use_gradle,
        custom_icon_path: icon,
        android_template_path: settings.android_template_path.clone(),
        windows_template_path: settings.windows_template_path.clone(),
        linux_template_path: settings.linux_template_path.clone(),
        signing_mode: SigningMode::parse(&settings.export_signing).unwrap_or(SigningMode::Debug),
        keystore_path: {
            let p = settings.keystore_path.trim();
            if p.is_empty() {
                None
            } else {
                Some(PathBuf::from(p))
            }
        },
        keystore_alias: {
            let a = settings.keystore_alias.trim();
            if a.is_empty() {
                None
            } else {
                Some(a.to_string())
            }
        },
        android_abi: {
            let a = settings.android_abi.trim();
            if a.is_empty() {
                None
            } else {
                Some(a.to_string())
            }
        },
    }
}

fn resolve_icon_path(project_dir: &Path, custom: &str) -> Option<String> {
    let raw = custom.trim();
    if !raw.is_empty() {
        let p = PathBuf::from(raw);
        let full = if p.is_absolute() {
            p
        } else {
            project_dir.join(p)
        };
        if full.is_file() {
            return Some(full.to_string_lossy().into_owned());
        }
    }
    let fallback = project_dir.join("icon.png");
    if fallback.is_file() {
        Some(fallback.to_string_lossy().into_owned())
    } else {
        None
    }
}

fn load_main_scene(project_dir: &Path) -> Result<(String, String), String> {
    let scenes_dir = project_dir.join("scenes");
    let mut candidates = Vec::new();
    if scenes_dir.is_dir() {
        let mut names: Vec<_> = fs::read_dir(&scenes_dir)
            .map_err(|e| format!("failed to read scenes dir: {e}"))?
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("json"))
            })
            .collect();
        names.sort();
        candidates = names;
    }
    let preferred = scenes_dir.join("Main.json");
    let scene_path = if preferred.is_file() {
        preferred
    } else if let Some(first) = candidates.first() {
        first.clone()
    } else {
        return Err(format!(
            "project '{}' has no scenes/*.json file",
            project_dir.display()
        ));
    };
    let scene_json = fs::read_to_string(&scene_path)
        .map_err(|e| format!("failed to read scene '{}': {e}", scene_path.display()))?;
    let mut main_script = serde_json::from_str::<serde_json::Value>(&scene_json)
        .ok()
        .and_then(|v| {
            v.get("main_script")
                .and_then(|s| s.as_str())
                .map(str::to_string)
        })
        .unwrap_or_default();
    let script_path = project_dir.join("scripts").join("main.bb");
    if script_path.is_file() {
        main_script = fs::read_to_string(&script_path)
            .map_err(|e| format!("failed to read scripts/main.bb: {e}"))?;
    }
    Ok((scene_json, main_script))
}

fn collect_project_assets(project_dir: &Path) -> Result<Vec<ExtraPakAsset>, String> {
    let mut extra = Vec::new();
    collect_assets_recursive(project_dir, project_dir, &mut extra)?;
    extra.sort_by(|a, b| a.path.cmp(&b.path));
    extra.dedup_by(|a, b| a.path == b.path);
    Ok(extra)
}

fn collect_assets_recursive(
    root: &Path,
    dir: &Path,
    extra: &mut Vec<ExtraPakAsset>,
) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("failed to read '{}': {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("failed to read project entry: {e}"))?;
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || name == "exports" || name == "crashes" || name == "trash" {
            continue;
        }
        if path.is_dir() {
            collect_assets_recursive(root, &path, extra)?;
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .map_err(|e| format!("failed to relativize asset path: {e}"))?
            .to_string_lossy()
            .replace('\\', "/");
        if rel == "project.json" || rel == "project.bbe" || rel.starts_with("scenes/") {
            if rel.starts_with("scenes/") && rel.ends_with(".json") {
                let bytes = fs::read(&path).map_err(|e| format!("failed to read '{rel}': {e}"))?;
                extra.push(ExtraPakAsset {
                    path: rel,
                    kind: AssetKind::Script,
                    bytes,
                });
            }
            continue;
        }
        if rel == "scripts/main.bb" {
            continue;
        }
        let bytes = fs::read(&path).map_err(|e| format!("failed to read '{rel}': {e}"))?;
        extra.push(ExtraPakAsset {
            path: rel.clone(),
            kind: infer_asset_kind(&rel),
            bytes,
        });
    }
    Ok(())
}

pub fn export_game(request: &GameExportRequest) -> Result<GameExportResult, String> {
    let templates_dir = request
        .templates_dir
        .clone()
        .unwrap_or_else(default_templates_dir);
    let _ = install_bundled_templates(&templates_dir);
    let (pak_bytes, identity) = pack_project_dir(&request.project_dir)?;
    match request.platform {
        GameExportPlatform::Bbpak => {
            if let Some(parent) = request.output_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("failed to create output dir: {e}"))?;
            }
            fs::write(&request.output_path, &pak_bytes)
                .map_err(|e| format!("failed to write .bbpak: {e}"))?;
            Ok(GameExportResult {
                platform: request.platform,
                output_path: request.output_path.clone(),
                pak_bytes: pak_bytes.len(),
                total_bytes: pak_bytes.len() as u64,
                signing_fingerprint: None,
                message: format!("Exported .bbpak to {}", request.output_path.display()),
            })
        }
        GameExportPlatform::Android => export_android(request, &templates_dir, &pak_bytes, &identity),
        GameExportPlatform::Windows => export_windows(request, &templates_dir, &pak_bytes, &identity),
        GameExportPlatform::Linux => export_linux(request, &templates_dir, &pak_bytes, &identity),
    }
}

fn spec_from_identity(identity: &DiskExportIdentity, use_gradle: bool) -> ExportBuildSpec {
    ExportBuildSpec {
        app_name: identity.app_name.clone(),
        package_id: identity.package_id.clone(),
        version_code: identity.version_code,
        version_name: identity.version_name.clone(),
        permissions: identity.permissions.clone(),
        orientation: identity.orientation.clone(),
        renderer_preference: identity.renderer_preference.clone(),
        target_fps: identity.target_fps,
        use_gradle,
        custom_icon_path: identity.custom_icon_path.clone(),
    }
}

fn export_android(
    request: &GameExportRequest,
    templates_dir: &Path,
    pak_bytes: &[u8],
    identity: &DiskExportIdentity,
) -> Result<GameExportResult, String> {
    let spec = spec_from_identity(identity, request.use_gradle || identity.use_gradle);
    if spec.use_gradle {
        let report = export_android_gradle_project(pak_bytes, &spec, &request.output_path)?;
        return Ok(result_from_report(
            GameExportPlatform::Android,
            report,
            "Exported Android Gradle project",
        ));
    }
    let override_path = request.template_override.clone().or_else(|| {
        let p = identity.android_template_path.trim();
        if p.is_empty() {
            None
        } else {
            Some(PathBuf::from(p))
        }
    });
    let abi = request
        .android_abi
        .clone()
        .or_else(|| identity.android_abi.clone());
    let template = resolve_template(
        GameExportPlatform::Android,
        templates_dir,
        override_path.as_deref(),
        abi.as_deref(),
        request.allow_download,
        request.force_template_version,
    )?;
    if let Some(parent) = request.output_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("failed to create output dir: {e}"))?;
    }
    let signing = request.signing_mode;
    let report = match signing {
        SigningMode::Keystore => sign_with_user_keystore(
            &template,
            pak_bytes,
            &spec,
            &request.output_path,
            request
                .keystore_path
                .as_deref()
                .or(identity.keystore_path.as_deref()),
            request
                .keystore_alias
                .as_deref()
                .or(identity.keystore_alias.as_deref()),
        )?,
        SigningMode::Project => {
            let vault = default_external_key_vault_dir();
            export_android_apk_from_template_signed(
                &template,
                pak_bytes,
                &spec,
                &request.output_path,
                &vault,
                true,
            )?
        }
        SigningMode::Debug => {
            let vault = default_external_key_vault_dir();
            let debug_vault = vault.join("debug");
            crate::export::export_android_apk_from_template_signed_as(
                &template,
                pak_bytes,
                &spec,
                &request.output_path,
                &debug_vault,
                true,
                "com.bludosdev.bbe.debug",
                "BBE Debug",
                Some("bbe-debug-export"),
            )?
        }
    };
    Ok(result_from_report(
        GameExportPlatform::Android,
        report,
        "Exported signed Android APK",
    ))
}

pub fn sign_with_user_keystore(
    template: &Path,
    pak_bytes: &[u8],
    spec: &ExportBuildSpec,
    output_apk: &Path,
    keystore_path: Option<&Path>,
    alias: Option<&str>,
) -> Result<PlatformExportReport, String> {
    let keystore = keystore_path.ok_or_else(|| {
        "keystore signing requires --keystore or project settings keystore_path".to_string()
    })?;
    if !keystore.is_file() {
        return Err(format!("keystore '{}' was not found", keystore.display()));
    }
    let unsigned = output_apk.with_extension("unsigned.apk");
    let unsigned_report =
        export_android_apk_from_template(template, pak_bytes, spec, &unsigned)?;
    let password = env::var("BBE_EXPORT_KEYSTORE_PASSWORD").unwrap_or_default();
    if password.is_empty() {
        let _ = fs::remove_file(&unsigned);
        return Err(
            "keystore signing requires BBE_EXPORT_KEYSTORE_PASSWORD in the environment".to_string(),
        );
    }
    let alias = alias.unwrap_or("bbe");
    let apksigner = find_apksigner().ok_or_else(|| {
        "user keystore signing needs Android build-tools apksigner on PATH or ANDROID_HOME".to_string()
    })?;
    let status = Command::new(&apksigner)
        .env("BBE_APKSIGNER_KS_PASS", &password)
        .args([
            "sign",
            "--ks",
            &keystore.to_string_lossy(),
            "--ks-pass",
            "env:BBE_APKSIGNER_KS_PASS",
            "--ks-key-alias",
            alias,
            "--out",
            &output_apk.to_string_lossy(),
        ])
        .arg(&unsigned)
        .status()
        .map_err(|e| format!("failed to run apksigner: {e}"))?;
    let _ = fs::remove_file(&unsigned);
    if !status.success() {
        return Err(format!("apksigner failed with {status}"));
    }
    let verify = Command::new(&apksigner)
        .args(["verify", "--print-certs"])
        .arg(output_apk)
        .status()
        .map_err(|e| format!("failed to verify APK: {e}"))?;
    if !verify.success() {
        return Err("apksigner verify failed for the exported APK".to_string());
    }
    let total = fs::metadata(output_apk)
        .map(|m| m.len())
        .unwrap_or(unsigned_report.total_bytes);
    Ok(PlatformExportReport {
        target: ExportTarget::AndroidApk,
        output_path: output_apk.to_path_buf(),
        pak_bytes: pak_bytes.len(),
        total_bytes: total,
        entries_written: unsigned_report.entries_written,
        signing_fingerprint: Some(format!("keystore:{alias}")),
        signing_key_vault_path: Some(keystore.to_string_lossy().into_owned()),
    })
}

fn find_apksigner() -> Option<PathBuf> {
    if let Ok(path) = env::var("BBE_APKSIGNER") {
        let p = PathBuf::from(path);
        if p.is_file() {
            return Some(p);
        }
    }
    if Command::new("apksigner")
        .arg("--version")
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
    {
        return Some(PathBuf::from("apksigner"));
    }
    let sdk = env::var("ANDROID_HOME")
        .or_else(|_| env::var("ANDROID_SDK_ROOT"))
        .ok()?;
    let build_tools = PathBuf::from(sdk).join("build-tools");
    let mut versions: Vec<_> = fs::read_dir(build_tools).ok()?.flatten().collect();
    versions.sort_by_key(|e| e.file_name());
    for entry in versions.into_iter().rev() {
        let candidate = entry.path().join("apksigner");
        if candidate.is_file() {
            return Some(candidate);
        }
        let bat = entry.path().join("apksigner.bat");
        if bat.is_file() {
            return Some(bat);
        }
    }
    None
}

fn export_windows(
    request: &GameExportRequest,
    templates_dir: &Path,
    pak_bytes: &[u8],
    identity: &DiskExportIdentity,
) -> Result<GameExportResult, String> {
    let spec = spec_from_identity(identity, false);
    let override_path = request.template_override.clone().or_else(|| {
        let p = identity.windows_template_path.trim();
        if p.is_empty() {
            None
        } else {
            Some(PathBuf::from(p))
        }
    });
    let template = resolve_template(
        GameExportPlatform::Windows,
        templates_dir,
        override_path.as_deref(),
        None,
        request.allow_download,
        request.force_template_version,
    )?;
    let staging = if request
        .output_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        request.output_path.with_extension("win64")
    } else {
        request.output_path.clone()
    };
    let report = export_windows_bundle_from_template(&template, pak_bytes, &spec, &staging)?;
    let zip_path = if request
        .output_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        request.output_path.clone()
    } else {
        PathBuf::from(format!("{}.zip", staging.display()))
    };
    zip_directory(&staging, &zip_path)?;
    Ok(GameExportResult {
        platform: GameExportPlatform::Windows,
        output_path: zip_path.clone(),
        pak_bytes: pak_bytes.len(),
        total_bytes: fs::metadata(&zip_path).map(|m| m.len()).unwrap_or(report.total_bytes),
        signing_fingerprint: None,
        message: format!(
            "Exported Windows zip to {} (folder {})",
            zip_path.display(),
            staging.display()
        ),
    })
}

fn export_linux(
    request: &GameExportRequest,
    templates_dir: &Path,
    pak_bytes: &[u8],
    identity: &DiskExportIdentity,
) -> Result<GameExportResult, String> {
    let spec = spec_from_identity(identity, false);
    let override_path = request.template_override.clone().or_else(|| {
        let p = identity.linux_template_path.trim();
        if p.is_empty() {
            None
        } else {
            Some(PathBuf::from(p))
        }
    });
    let template = resolve_template(
        GameExportPlatform::Linux,
        templates_dir,
        override_path.as_deref(),
        None,
        request.allow_download,
        request.force_template_version,
    )?;
    let staging = if request.output_path.extension().and_then(|e| e.to_str()) == Some("gz")
        || request
            .output_path
            .to_string_lossy()
            .ends_with(".tar.gz")
    {
        let stem = request
            .output_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("game.tar.gz")
            .trim_end_matches(".tar.gz")
            .trim_end_matches(".tgz");
        request
            .output_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(stem)
    } else {
        request.output_path.clone()
    };
    let report = export_linux_bundle_from_template(&template, pak_bytes, &spec, &staging)?;
    let tar_path = if request
        .output_path
        .to_string_lossy()
        .ends_with(".tar.gz")
        || request.output_path.extension().and_then(|e| e.to_str()) == Some("gz")
    {
        request.output_path.clone()
    } else {
        PathBuf::from(format!("{}.tar.gz", staging.display()))
    };
    tar_gz_directory(&staging, &tar_path)?;
    let appimage = try_write_appimage(&staging, identity, &tar_path).ok();
    let extra = appimage
        .as_ref()
        .map(|p| format!("; AppImage {}", p.display()))
        .unwrap_or_default();
    Ok(GameExportResult {
        platform: GameExportPlatform::Linux,
        output_path: tar_path.clone(),
        pak_bytes: pak_bytes.len(),
        total_bytes: fs::metadata(&tar_path).map(|m| m.len()).unwrap_or(report.total_bytes),
        signing_fingerprint: None,
        message: format!(
            "Exported Linux tar.gz to {} (folder {}){extra}",
            tar_path.display(),
            staging.display()
        ),
    })
}

fn result_from_report(
    platform: GameExportPlatform,
    report: PlatformExportReport,
    prefix: &str,
) -> GameExportResult {
    GameExportResult {
        platform,
        output_path: report.output_path.clone(),
        pak_bytes: report.pak_bytes,
        total_bytes: report.total_bytes,
        signing_fingerprint: report.signing_fingerprint.clone(),
        message: format!("{prefix} -> {}", report.output_path.display()),
    }
}

pub fn zip_directory(dir: &Path, zip_path: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    collect_zip_files(dir, dir, &mut files)?;
    if files.is_empty() {
        return Err(format!("nothing to zip in '{}'", dir.display()));
    }
    let bytes = zip_store_named_files(&files);
    if let Some(parent) = zip_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("failed to create zip dir: {e}"))?;
    }
    fs::write(zip_path, bytes).map_err(|e| format!("failed to write zip: {e}"))?;
    Ok(())
}

fn collect_zip_files(
    root: &Path,
    dir: &Path,
    files: &mut Vec<(String, Vec<u8>)>,
) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|e| format!("failed to read zip dir: {e}"))? {
        let entry = entry.map_err(|e| format!("failed to read zip entry: {e}"))?;
        let path = entry.path();
        if path.is_dir() {
            collect_zip_files(root, &path, files)?;
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .map_err(|e| format!("failed to relativize zip path: {e}"))?
            .to_string_lossy()
            .replace('\\', "/");
        let data = fs::read(&path).map_err(|e| format!("failed to read zip file: {e}"))?;
        files.push((rel, data));
    }
    Ok(())
}

pub fn tar_gz_directory(dir: &Path, tar_path: &Path) -> Result<(), String> {
    let folder_name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("game")
        .to_string();
    let mut tar = Vec::new();
    append_tar_dir(&mut tar, dir, &folder_name)?;
    tar.extend_from_slice(&[0u8; 1024]);
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder
        .write_all(&tar)
        .map_err(|e| format!("failed to gzip tar: {e}"))?;
    let gz = encoder
        .finish()
        .map_err(|e| format!("failed to finish gzip: {e}"))?;
    if let Some(parent) = tar_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("failed to create tar dir: {e}"))?;
    }
    fs::write(tar_path, gz).map_err(|e| format!("failed to write tar.gz: {e}"))?;
    Ok(())
}

fn append_tar_dir(tar: &mut Vec<u8>, dir: &Path, prefix: &str) -> Result<(), String> {
    let dir_name = if prefix.ends_with('/') {
        prefix.to_string()
    } else {
        format!("{prefix}/")
    };
    append_tar_header(tar, &dir_name, 0, b'5', 0o755)?;
    for entry in fs::read_dir(dir).map_err(|e| format!("failed to read tar dir: {e}"))? {
        let entry = entry.map_err(|e| format!("failed to read tar entry: {e}"))?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let child = format!("{prefix}/{name}");
        if path.is_dir() {
            append_tar_dir(tar, &path, &child)?;
            continue;
        }
        let data = fs::read(&path).map_err(|e| format!("failed to read tar file: {e}"))?;
        let mode = if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n == "game.bbpak" || n.ends_with(".txt") || n.ends_with(".json"))
        {
            0o644
        } else {
            0o755
        };
        append_tar_header(tar, &child, data.len() as u64, b'0', mode)?;
        tar.extend_from_slice(&data);
        let pad = (512 - (data.len() % 512)) % 512;
        tar.extend(std::iter::repeat(0u8).take(pad));
    }
    Ok(())
}

fn append_tar_header(
    tar: &mut Vec<u8>,
    name: &str,
    size: u64,
    typeflag: u8,
    mode: u32,
) -> Result<(), String> {
    let mut header = [0u8; 512];
    if name.len() <= 100 {
        header[..name.len()].copy_from_slice(name.as_bytes());
    } else {
        // POSIX USTAR allows splitting at '/' into prefix (<=155 bytes) + name (<=100 bytes).
        let split_at = name
            .match_indices('/')
            .map(|(idx, _)| idx)
            .find(|&idx| idx <= 155 && name.len() - idx - 1 <= 100);
        if let Some(idx) = split_at {
            let prefix = &name[..idx];
            let short_name = &name[idx + 1..];
            header[..short_name.len()].copy_from_slice(short_name.as_bytes());
            header[345..345 + prefix.len()].copy_from_slice(prefix.as_bytes());
        } else {
            return Err(format!("tar path too long for USTAR header: {name}"));
        }
    }
    write_octal(&mut header[100..108], mode as u64, 7);
    write_octal(&mut header[108..116], 0, 7);
    write_octal(&mut header[116..124], 0, 7);
    write_octal(&mut header[124..136], size, 11);
    write_octal(&mut header[136..148], 0, 11);
    header[148..156].fill(b' ');
    header[156] = typeflag;
    header[257..263].copy_from_slice(b"ustar\0");
    header[263..265].copy_from_slice(b"00");
    let sum: u32 = header.iter().map(|b| *b as u32).sum();
    let checksum = format!("{sum:06o}\0 ");
    header[148..156].copy_from_slice(checksum.as_bytes());
    tar.extend_from_slice(&header);
    Ok(())
}

fn write_octal(dst: &mut [u8], value: u64, digits: usize) {
    let text = format!("{value:0digits$o}");
    let bytes = text.as_bytes();
    let start = dst.len().saturating_sub(bytes.len() + 1);
    dst.fill(0);
    dst[start..start + bytes.len()].copy_from_slice(bytes);
}

fn find_appimagetool() -> Option<PathBuf> {
    if let Ok(path) = env::var("BBE_APPIMAGETOOL") {
        let p = PathBuf::from(path);
        if p.is_file() {
            return Some(p);
        }
    }
    for name in ["appimagetool", "appimagetool-x86_64.AppImage"] {
        if Command::new(name)
            .arg("--version")
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
        {
            return Some(PathBuf::from(name));
        }
        if Command::new(name)
            .args(["--appimage-extract-and-run", "--version"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
        {
            return Some(PathBuf::from(name));
        }
    }
    None
}

fn default_appimage_icon_png() -> Vec<u8> {
    vec![
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ]
}

fn try_write_appimage(
    staging: &Path,
    identity: &DiskExportIdentity,
    tar_path: &Path,
) -> Result<PathBuf, String> {
    let tool = find_appimagetool().ok_or_else(|| "appimagetool not installed".to_string())?;
    let appdir = staging.with_extension("AppDir");
    let _ = fs::remove_dir_all(&appdir);
    fs::create_dir_all(appdir.join("usr/bin")).map_err(|e| e.to_string())?;
    copy_dir_contents(staging, &appdir.join("usr/bin"))?;
    let bin_name = identity
        .app_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        .collect::<String>();
    let bin_name = if bin_name.is_empty() {
        "BbeGame".to_string()
    } else {
        bin_name
    };
    let desktop = format!(
        "[Desktop Entry]\nType=Application\nName={}\nExec={}\nIcon=bbe-game\nCategories=Game;\n",
        identity.app_name, bin_name
    );
    fs::write(appdir.join("bbe-game.desktop"), desktop).map_err(|e| e.to_string())?;
    let icon_src = identity
        .custom_icon_path
        .as_deref()
        .map(PathBuf::from)
        .filter(|p| p.is_file());
    if let Some(icon) = icon_src {
        fs::copy(&icon, appdir.join("bbe-game.png")).map_err(|e| e.to_string())?;
    } else {
        fs::write(appdir.join("bbe-game.png"), default_appimage_icon_png())
            .map_err(|e| e.to_string())?;
    }
    fs::write(
        appdir.join("AppRun"),
        format!(
            "#!/bin/sh\nHERE=\"$(dirname \"$(readlink -f \"$0\")\")\"\ncd \"$HERE/usr/bin\"\nexec \"./{bin_name}\" \"$@\"\n"
        ),
    )
    .map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(appdir.join("AppRun"))
            .map_err(|e| e.to_string())?
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(appdir.join("AppRun"), perms).map_err(|e| e.to_string())?;
    }
    let out = tar_path.with_extension("").with_extension("AppImage");
    let mut cmd = Command::new(&tool);
    if tool
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.ends_with(".AppImage"))
    {
        cmd.arg("--appimage-extract-and-run");
    }
    let status = cmd
        .env("ARCH", "x86_64")
        .arg(&appdir)
        .arg(&out)
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        let retry = Command::new(&tool)
            .arg("--appimage-extract-and-run")
            .env("ARCH", "x86_64")
            .arg(&appdir)
            .arg(&out)
            .status()
            .map_err(|e| e.to_string())?;
        if !retry.success() {
            return Err("appimagetool failed".to_string());
        }
    }
    Ok(out)
}

fn copy_dir_contents(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir_contents(&from, &to)?;
        } else {
            fs::copy(&from, &to).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn parse_cli_args(args: &[String]) -> Result<Option<GameExportRequest>, String> {
    let mut export = None;
    let mut out = None;
    let mut project = None;
    let mut templates = None;
    let mut template = None;
    let mut abi = None;
    let mut signing = SigningMode::Debug;
    let mut keystore = None;
    let mut alias = None;
    let mut gradle = false;
    let mut download = true;
    let mut force = false;
    let mut dry_run = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--export" => {
                i += 1;
                export = Some(GameExportPlatform::parse(
                    args.get(i).ok_or("--export requires a platform")?,
                )?);
            }
            "--out" => {
                i += 1;
                out = Some(PathBuf::from(
                    args.get(i).ok_or("--out requires a path")?,
                ));
            }
            "--project" => {
                i += 1;
                project = Some(PathBuf::from(
                    args.get(i).ok_or("--project requires a directory")?,
                ));
            }
            "--templates" => {
                i += 1;
                templates = Some(PathBuf::from(
                    args.get(i).ok_or("--templates requires a directory")?,
                ));
            }
            "--template" => {
                i += 1;
                template = Some(PathBuf::from(
                    args.get(i).ok_or("--template requires a path")?,
                ));
            }
            "--abi" => {
                i += 1;
                abi = Some(args.get(i).ok_or("--abi requires a value")?.clone());
            }
            "--signing" => {
                i += 1;
                signing = SigningMode::parse(args.get(i).ok_or("--signing requires a value")?)?;
            }
            "--keystore" => {
                i += 1;
                keystore = Some(PathBuf::from(
                    args.get(i).ok_or("--keystore requires a path")?,
                ));
                signing = SigningMode::Keystore;
            }
            "--alias" => {
                i += 1;
                alias = Some(args.get(i).ok_or("--alias requires a value")?.clone());
            }
            "--gradle" => gradle = true,
            "--no-download" => download = false,
            "--force-templates" => force = true,
            "--download-dry-run" => dry_run = true,
            "--help-export" => {
                return Err(cli_help());
            }
            _ => {}
        }
        i += 1;
    }
    let Some(platform) = export else {
        if dry_run {
            return Err(format!(
                "DRYRUN\n{}",
                dry_run_template_download(LINUX_TEMPLATE)
            ));
        }
        return Ok(None);
    };
    if dry_run {
        let file_name = platform.template_file_name().unwrap_or(LINUX_TEMPLATE);
        return Err(format!(
            "DRYRUN\n{}",
            dry_run_template_download(file_name)
        ));
    }
    let project_dir = project.ok_or("--export requires --project <dir>")?;
    let output_path = out.ok_or("--export requires --out <path>")?;
    Ok(Some(GameExportRequest {
        platform,
        project_dir,
        output_path,
        templates_dir: templates,
        template_override: template,
        android_abi: abi,
        use_gradle: gradle,
        signing_mode: signing,
        keystore_path: keystore,
        keystore_alias: alias,
        allow_download: download,
        force_template_version: force,
    }))
}

pub fn cli_help() -> String {
    "bbe-studio --export <android|windows|linux|bbpak> --out <path> --project <dir> [--templates <dir>] [--template <file>] [--abi arm64-v8a] [--signing debug|project|keystore] [--keystore <path>] [--alias <name>] [--gradle] [--no-download] [--force-templates] [--download-dry-run]".to_string()
}

pub fn run_cli_export(args: &[String]) -> Result<Option<GameExportResult>, String> {
    match parse_cli_args(args)? {
        Some(req) => export_game(&req).map(Some),
        None => Ok(None),
    }
}

pub fn write_template_manifest(dir: &Path, templates: &[&str]) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("failed to create templates dir: {e}"))?;
    let manifest = TemplateManifest {
        engine_version: ENGINE_VERSION.to_string(),
        templates: templates.iter().map(|s| (*s).to_string()).collect(),
    };
    let json = serde_json::to_string_pretty(&manifest)
        .map_err(|e| format!("failed to serialize template manifest: {e}"))?;
    fs::write(dir.join(TEMPLATE_MANIFEST), json)
        .map_err(|e| format!("failed to write template manifest: {e}"))?;
    Ok(())
}

pub fn extract_android_assets_from_apk(apk_path: &Path, dest_dir: &Path) -> Result<usize, String> {
    let bytes = fs::read(apk_path).map_err(|e| format!("failed to read editor APK: {e}"))?;
    let entries = parse_zip_named_entries(&bytes)?;
    fs::create_dir_all(dest_dir).map_err(|e| format!("failed to create templates dir: {e}"))?;
    let mut n = 0usize;
    for (name, data) in entries {
        let file_name = name.rsplit('/').next().unwrap_or(&name);
        if name.starts_with("assets/templates/") && is_template_file_name(file_name) {
            fs::write(dest_dir.join(file_name), data)
                .map_err(|e| format!("failed to extract template '{file_name}': {e}"))?;
            n += 1;
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_sample_project(root: &Path) {
        fs::create_dir_all(root.join("scenes")).unwrap();
        fs::create_dir_all(root.join("scripts")).unwrap();
        let settings = serde_json::json!({
            "app_name": "SampleExport",
            "package_id": "com.bbe.sampleexport",
            "version_code": 2,
            "version_name": "1.2.3",
            "orientation": "Landscape",
            "renderer_preference": "Vulkan",
            "target_fps": 60
        });
        fs::write(root.join("project.json"), serde_json::to_vec_pretty(&settings).unwrap()).unwrap();
        let scene = serde_json::json!({
            "name": "Main",
            "next_node_id": 2,
            "main_script": "on once {\n}\n",
            "nodes": []
        });
        fs::write(
            root.join("scenes/Main.json"),
            serde_json::to_vec_pretty(&scene).unwrap(),
        )
        .unwrap();
        fs::write(root.join("scripts/main.bb"), "on once {\n}\n").unwrap();
    }

    fn dummy_apk(path: &Path) {
        let files = vec![
            (
                "AndroidManifest.xml".to_string(),
                b"AXML_DUMMY".to_vec(),
            ),
            (
                "lib/arm64-v8a/libbbe_android.so".to_string(),
                vec![0x7F, b'E', b'L', b'F'],
            ),
        ];
        fs::write(path, zip_store_named_files(&files)).unwrap();
    }

    #[test]
    fn cli_parser_requires_platform_project_and_out() {
        let args = vec![
            "--export".into(),
            "linux".into(),
            "--project".into(),
            "/tmp/game".into(),
            "--out".into(),
            "/tmp/out.tar.gz".into(),
        ];
        let req = parse_cli_args(&args).unwrap().unwrap();
        assert_eq!(req.platform, GameExportPlatform::Linux);
        assert_eq!(req.project_dir, PathBuf::from("/tmp/game"));
        assert_eq!(req.output_path, PathBuf::from("/tmp/out.tar.gz"));
    }

    #[test]
    fn pack_and_export_linux_windows_android_from_sample_project() {
        let root = env::temp_dir().join(format!("bbe_game_export_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let project = root.join("SampleExport");
        let templates = root.join("templates");
        fs::create_dir_all(&templates).unwrap();
        write_sample_project(&project);
        dummy_apk(&templates.join(ANDROID_TEMPLATE_FAT));
        fs::write(templates.join(WINDOWS_TEMPLATE), b"MZ_DUMMY_EXE").unwrap();
        fs::write(templates.join(LINUX_TEMPLATE), b"\x7fELF_DUMMY").unwrap();
        write_template_manifest(
            &templates,
            &[ANDROID_TEMPLATE_FAT, WINDOWS_TEMPLATE, LINUX_TEMPLATE],
        )
        .unwrap();

        let linux_out = root.join("out/SampleExport-linux.tar.gz");
        let linux = export_game(&GameExportRequest {
            platform: GameExportPlatform::Linux,
            project_dir: project.clone(),
            output_path: linux_out.clone(),
            templates_dir: Some(templates.clone()),
            template_override: None,
            android_abi: None,
            use_gradle: false,
            signing_mode: SigningMode::Debug,
            keystore_path: None,
            keystore_alias: None,
            allow_download: false,
            force_template_version: false,
        })
        .expect("linux export");
        assert!(linux.output_path.is_file());
        assert!(root.join("out/SampleExport-linux/game.bbpak").is_file());

        let win_out = root.join("out/SampleExport-win64.zip");
        let windows = export_game(&GameExportRequest {
            platform: GameExportPlatform::Windows,
            project_dir: project.clone(),
            output_path: win_out.clone(),
            templates_dir: Some(templates.clone()),
            template_override: None,
            android_abi: None,
            use_gradle: false,
            signing_mode: SigningMode::Debug,
            keystore_path: None,
            keystore_alias: None,
            allow_download: false,
            force_template_version: false,
        })
        .expect("windows export");
        assert!(windows.output_path.is_file());

        let apk_out = root.join("out/SampleExport.apk");
        let android = export_game(&GameExportRequest {
            platform: GameExportPlatform::Android,
            project_dir: project.clone(),
            output_path: apk_out.clone(),
            templates_dir: Some(templates.clone()),
            template_override: None,
            android_abi: None,
            use_gradle: false,
            signing_mode: SigningMode::Debug,
            keystore_path: None,
            keystore_alias: None,
            allow_download: false,
            force_template_version: false,
        })
        .expect("android export");
        assert!(android.output_path.is_file());
        assert!(android.signing_fingerprint.is_some());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn version_mismatch_is_rejected_without_force() {
        let root = env::temp_dir().join(format!("bbe_tpl_ver_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join(LINUX_TEMPLATE), b"elf").unwrap();
        let manifest = TemplateManifest {
            engine_version: "9.9.9".to_string(),
            templates: vec![LINUX_TEMPLATE.to_string()],
        };
        fs::write(
            root.join(TEMPLATE_MANIFEST),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        let err = resolve_template(
            GameExportPlatform::Linux,
            &root,
            None,
            None,
            false,
            false,
        )
        .unwrap_err();
        assert!(err.contains("does not match"));
        let ok = resolve_template(
            GameExportPlatform::Linux,
            &root,
            None,
            None,
            false,
            true,
        )
        .unwrap();
        assert!(ok.is_file());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn tar_gz_round_trip_lists_exported_files() {
        let root = env::temp_dir().join(format!("bbe_tar_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let dir = root.join("SampleGame");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("game.bbpak"), b"pak").unwrap();
        fs::write(dir.join("SampleGame"), b"elf").unwrap();
        let tar_path = root.join("SampleGame.tar.gz");
        tar_gz_directory(&dir, &tar_path).unwrap();
        let gz = fs::read(&tar_path).unwrap();
        let mut decoder = flate2::read::GzDecoder::new(gz.as_slice());
        let mut raw = Vec::new();
        std::io::Read::read_to_end(&mut decoder, &mut raw).unwrap();
        let header = &raw[..512];
        let stored = std::str::from_utf8(&header[148..154]).unwrap().trim();
        let mut tmp = header.to_vec();
        tmp[148..156].fill(b' ');
        let sum: u32 = tmp.iter().map(|b| *b as u32).sum();
        assert_eq!(stored, format!("{sum:06o}"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn release_download_fallback_fetches_from_local_server() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::thread;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let payload = b"LOCAL_LINUX_TEMPLATE".to_vec();
        let server_payload = payload.clone();
        thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                thread::sleep(std::time::Duration::from_millis(20));
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let body = server_payload;
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(&body);
            }
        });
        unsafe {
            env::set_var(
                "BBE_TEMPLATE_RELEASE_BASE",
                format!("http://{addr}"),
            );
        }
        let dest = env::temp_dir().join(format!("bbe_dl_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dest);
        let downloaded = download_template(LINUX_TEMPLATE, &dest).expect("local download");
        let bytes = fs::read(&downloaded).unwrap();
        assert_eq!(bytes, payload);
        unsafe {
            env::remove_var("BBE_TEMPLATE_RELEASE_BASE");
        }
        let _ = fs::remove_dir_all(&dest);
    }
}
