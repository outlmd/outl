//! The app is back in the foreground.
//!
//! Both OSes can suspend or freeze the process while it is away, and the
//! network may have changed under the transport in the meantime, so the
//! platform tells it.
//! This is a signal, not a window: it asks for no transport start, waits for
//! nothing and records nothing.

use super::{guarded, BgSync, SlotState};

/// Signal a registered transport; `Pending` and `Disabled` do nothing.
pub(super) fn sync_resumed(bg: &BgSync) {
    guarded((), || {
        if let SlotState::Registered(reg) = bg.state() {
            reg.transport.resume_network();
        }
    });
}

/// Swift binding: `@_silgen_name("outl_ios_sync_resumed")`.
#[cfg(target_os = "ios")]
#[no_mangle]
pub extern "C" fn outl_ios_sync_resumed() {
    sync_resumed(super::global())
}

/// `NativeSync.syncResumed` in Kotlin.
///
/// **Do not delete on the evidence of a search:** the JVM binds it by the
/// mangled name, as explained above the other JNI exports in `bg_sync.rs`.
///
/// # Safety
///
/// Called by the JVM with a valid JNI env and class.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_app_outl_mobile_1app_NativeSync_syncResumed<'local>(
    mut unowned_env: jni::EnvUnowned<'local>,
    _class: jni::objects::JClass<'local>,
) {
    unowned_env
        .with_env(|_env: &mut jni::Env| {
            sync_resumed(super::global());
            Ok::<_, jni::errors::Error>(())
        })
        .resolve::<jni::errors::LogErrorAndDefault>()
}
