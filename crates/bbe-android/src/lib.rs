#![deny(warnings)]

use jni::EnvUnowned;
use jni::objects::{JClass, JObject, JString};
use jni::sys::jint;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

static SURFACE_ACTIVE: AtomicBool = AtomicBool::new(false);
static SURFACE_WIDTH: AtomicU32 = AtomicU32::new(0);
static SURFACE_HEIGHT: AtomicU32 = AtomicU32::new(0);

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_engineVersion<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> JString<'local> {
    unowned_env
        .with_env(|env| env.new_string("0.1.0"))
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_onSurfaceCreated<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    _surface: JObject<'local>,
    width: jint,
    height: jint,
) {
    SURFACE_WIDTH.store(width.max(1) as u32, Ordering::Release);
    SURFACE_HEIGHT.store(height.max(1) as u32, Ordering::Release);
    SURFACE_ACTIVE.store(true, Ordering::Release);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_onSurfaceChanged<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    width: jint,
    height: jint,
) {
    SURFACE_WIDTH.store(width.max(1) as u32, Ordering::Release);
    SURFACE_HEIGHT.store(height.max(1) as u32, Ordering::Release);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_onSurfaceDestroyed<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) {
    SURFACE_ACTIVE.store(false, Ordering::Release);
}
