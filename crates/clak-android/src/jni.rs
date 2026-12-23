//! What Kotlin calls: `dev.clak.android.Hub`. An error becomes an exception there.

use crate::{Questions, Running, origin};
use jni::JNIEnv;
use jni::objects::{JObject, JString, JValue};
use jni::sys::{jboolean, jint, jstring};
use serde_json::Value;
use std::os::fd::{FromRawFd, OwnedFd};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The app's one hub, with the questions it asks.
static RUNNING: Mutex<Option<(Running, Questions)>> = Mutex::new(None);

const STOPPED: &str = "the hub isn't running";

fn running() -> MutexGuard<'static, Option<(Running, Questions)>> {
    RUNNING.lock().unwrap_or_else(PoisonError::into_inner)
}

fn throw(env: &mut JNIEnv, message: &str) {
    // It fails only when an exception is already on its way.
    let _ = env.throw_new("java/lang/IllegalStateException", message);
}

/// A string from Kotlin; without it, an exception is on its way.
fn text(env: &mut JNIEnv, string: &JString) -> Option<String> {
    let read = env.get_string(string).map(String::from);
    read.map_err(|e| throw(env, &e.to_string())).ok()
}

/// Starts the hub, if it isn't already running, and returns its port.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_clak_android_Hub_start(
    mut env: JNIEnv,
    _this: JObject,
    home: JString,
) -> jint {
    let Some(home) = text(&mut env, &home) else {
        return 0;
    };
    let mut running = running();
    if let Some((hub, _)) = running.as_ref() {
        return hub.port().into();
    }
    let questions = Questions::default();
    match Running::start(Path::new(&home), questions.clone()) {
        Ok(hub) => running.insert((hub, questions)).0.port().into(),
        Err(e) => {
            throw(&mut env, &e);
            0
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_clak_android_Hub_stop(_env: JNIEnv, _this: JObject) {
    let stopped = running().take();
    if let Some((hub, questions)) = stopped {
        questions.close();
        hub.stop();
    }
}

/// An app's connection: `socket` is the hub's end, and becomes the hub's to close.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_clak_android_Hub_connect(
    mut env: JNIEnv,
    _this: JObject,
    socket: jint,
    package: JString,
    certificate: JString,
) {
    // SAFETY: Kotlin detaches the descriptor for this call, so nobody else owns it.
    let socket = unsafe { OwnedFd::from_raw_fd(socket) };
    let (Some(package), Some(certificate)) =
        (text(&mut env, &package), text(&mut env, &certificate))
    else {
        return;
    };
    let connected = match running().as_ref() {
        Some((hub, _)) => hub
            .connect_socket(socket, origin(&package, &certificate))
            .map_err(|e| e.to_string()),
        None => Err(STOPPED.to_owned()),
    };
    if let Err(e) = connected {
        throw(&mut env, &e);
    }
}

/// Waits for the hub's next question or withdrawal, as JSON; null once it has stopped.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_clak_android_Hub_next(env: JNIEnv, _this: JObject) -> jstring {
    // Not under the lock: it can wait for hours.
    let questions = running().as_ref().map(|(_, questions)| questions.clone());
    questions
        .and_then(|questions| questions.next())
        .and_then(|news| env.new_string(news.to_string()).ok())
        .map_or(std::ptr::null_mut(), |text| text.into_raw())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_clak_android_Hub_answer(
    mut env: JNIEnv,
    _this: JObject,
    id: JString,
    answer: JString,
    always: jboolean,
) -> jboolean {
    let (Some(id), Some(answer)) = (text(&mut env, &id), text(&mut env, &answer)) else {
        return 0;
    };
    let answered = running()
        .as_ref()
        .is_some_and(|(_, questions)| questions.answer(&id, &answer, always != 0));
    answered.into()
}

/// A request of Clak's own screen; `done.accept(String)` gets the answer, on a thread of the
/// hub.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_clak_android_Hub_request(
    mut env: JNIEnv,
    _this: JObject,
    request: JString,
    done: JObject,
) {
    let Some(request) = text(&mut env, &request) else {
        return;
    };
    let Ok(Value::Object(request)) = serde_json::from_str(&request) else {
        return throw(&mut env, "the request isn't a JSON object");
    };
    let (vm, done) = match (env.get_java_vm(), env.new_global_ref(done)) {
        (Ok(vm), Ok(done)) => (vm, done),
        (Err(e), _) | (_, Err(e)) => return throw(&mut env, &e.to_string()),
    };
    match running().as_ref() {
        Some((hub, _)) => hub.request(request, move |answer| {
            let Ok(mut env) = vm.attach_current_thread() else {
                return;
            };
            if let Ok(text) = env.new_string(answer.to_string()) {
                let called = env.call_method(
                    &done,
                    "accept",
                    "(Ljava/lang/Object;)V",
                    &[JValue::Object(&text)],
                );
                // An exception in Kotlin's callback must not reach the hub's thread.
                if called.is_err() {
                    let _ = env.exception_clear();
                }
            }
        }),
        None => throw(&mut env, STOPPED),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_clak_android_Hub_version(env: JNIEnv, _this: JObject) -> jstring {
    // On failure an exception is pending, and null is what Kotlin never sees.
    env.new_string(crate::version())
        .map_or(std::ptr::null_mut(), |text| text.into_raw())
}
