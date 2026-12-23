//! What Kotlin calls: `dev.clak.android.Hub`. An error becomes an exception there.

use crate::Running;
use jni::JNIEnv;
use jni::objects::{JObject, JString};
use jni::sys::{jint, jstring};
use std::path::Path;
use std::sync::{Mutex, PoisonError};

/// The app's one hub: Android can recreate the activity, the process stays.
static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

fn throw(env: &mut JNIEnv, message: &str) {
    // It fails only when an exception is already on its way.
    let _ = env.throw_new("java/lang/IllegalStateException", message);
}

/// Starts the hub, if it isn't already running, and returns its port.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_clak_android_Hub_start(
    mut env: JNIEnv,
    _this: JObject,
    home: JString,
) -> jint {
    let home: String = match env.get_string(&home) {
        Ok(home) => home.into(),
        Err(e) => {
            throw(&mut env, &e.to_string());
            return 0;
        }
    };
    let mut running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(hub) = running.as_ref() {
        return hub.port().into();
    }
    match Running::start(Path::new(&home)) {
        Ok(hub) => running.insert(hub).port().into(),
        Err(e) => {
            throw(&mut env, &e);
            0
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_clak_android_Hub_stop(_env: JNIEnv, _this: JObject) {
    let running = RUNNING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if let Some(hub) = running {
        hub.stop();
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_clak_android_Hub_version(env: JNIEnv, _this: JObject) -> jstring {
    // On failure an exception is pending, and null is what Kotlin never sees.
    env.new_string(crate::version())
        .map_or(std::ptr::null_mut(), |text| text.into_raw())
}
