//! What Kotlin calls: `dev.clak.android.NativeHub`. An error becomes an exception there.

use crate::{Key, Running, Screen, origin};
use jni::JNIEnv;
use jni::objects::{JByteArray, JObject, JString, JValue};
use jni::sys::{jboolean, jint, jstring};
use serde_json::{Map, Value};
use std::os::fd::{FromRawFd, OwnedFd};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The app's one hub, with the screen it shows on.
static RUNNING: Mutex<Option<(Running, Screen)>> = Mutex::new(None);

const STOPPED: &str = "the hub isn't running";

fn running() -> MutexGuard<'static, Option<(Running, Screen)>> {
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
pub extern "system" fn Java_dev_clak_android_NativeHub_start(
    mut env: JNIEnv,
    _this: JObject,
    home: JString,
    key: JByteArray,
) -> jint {
    let Some(home) = text(&mut env, &home) else {
        return 0;
    };
    let key = env.convert_byte_array(&key).ok();
    let Some(key) = key.and_then(|key| Key::try_from(key).ok()) else {
        throw(&mut env, "the key isn't 32 bytes");
        return 0;
    };
    let mut running = running();
    if let Some((hub, _)) = running.as_ref() {
        return hub.port().into();
    }
    let screen = Screen::default();
    match Running::start(Path::new(&home), screen.clone(), &key) {
        Ok(hub) => running.insert((hub, screen)).0.port().into(),
        Err(e) => {
            throw(&mut env, &e);
            0
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_clak_android_NativeHub_stop(_env: JNIEnv, _this: JObject) {
    let stopped = running().take();
    if let Some((hub, screen)) = stopped {
        screen.close();
        hub.stop();
    }
}

/// An app's connection: `socket` is the hub's end, and becomes the hub's to close.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_clak_android_NativeHub_connect(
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

/// Waits for the hub's next news, as JSON (see [`Screen::next`]); null once it has stopped.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_clak_android_NativeHub_next(
    env: JNIEnv,
    _this: JObject,
) -> jstring {
    // Not under the lock: it can wait for hours.
    let screen = running().as_ref().map(|(_, screen)| screen.clone());
    screen
        .and_then(|screen| screen.next())
        .and_then(|news| env.new_string(news.to_string()).ok())
        .map_or(std::ptr::null_mut(), |text| text.into_raw())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_clak_android_NativeHub_answer(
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
        .is_some_and(|(_, screen)| screen.answer(&id, &answer, always != 0));
    answered.into()
}

/// An object from Kotlin, in JSON; without it, an exception is on its way.
fn object(env: &mut JNIEnv, string: &JString) -> Option<Map<String, Value>> {
    match serde_json::from_str(&text(env, string)?) {
        Ok(Value::Object(object)) => Some(object),
        _ => {
            throw(env, "not a JSON object");
            None
        }
    }
}

/// `done.accept(String)`, to be called with an answer on a thread of the hub.
fn callback(env: &mut JNIEnv, done: JObject) -> Option<impl FnOnce(Value) + Send + 'static> {
    let (vm, done) = match (env.get_java_vm(), env.new_global_ref(done)) {
        (Ok(vm), Ok(done)) => (vm, done),
        (Err(e), _) | (_, Err(e)) => {
            throw(env, &e.to_string());
            return None;
        }
    };
    Some(move |answer: Value| {
        let Ok(mut env) = vm.attach_current_thread() else {
            return;
        };
        let Ok(text) = env.new_string(answer.to_string()) else {
            return;
        };
        let arguments = [JValue::Object(&text)];
        let called = env.call_method(&done, "accept", "(Ljava/lang/Object;)V", &arguments);
        // An exception in Kotlin's callback must not reach the hub's thread.
        if called.is_err() {
            let _ = env.exception_clear();
        }
    })
}

/// A request of Clak's own screen, as an agent.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_clak_android_NativeHub_request(
    mut env: JNIEnv,
    _this: JObject,
    request: JString,
    done: JObject,
) {
    let (Some(request), Some(done)) = (object(&mut env, &request), callback(&mut env, done)) else {
        return;
    };
    match running().as_ref() {
        Some((hub, _)) => hub.request(request, done),
        None => throw(&mut env, STOPPED),
    }
}

/// A command the user runs on the panel.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_clak_android_NativeHub_run(
    mut env: JNIEnv,
    _this: JObject,
    resource: JString,
    tool: JString,
    arguments: JString,
    done: JObject,
) {
    let (Some(resource), Some(tool)) = (text(&mut env, &resource), text(&mut env, &tool)) else {
        return;
    };
    let (Some(arguments), Some(done)) = (object(&mut env, &arguments), callback(&mut env, done))
    else {
        return;
    };
    match running().as_ref() {
        Some((hub, _)) => hub.run(&resource, &tool, arguments, done),
        None => throw(&mut env, STOPPED),
    }
}

/// What the user does on the panel.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_clak_android_NativeHub_panel(
    mut env: JNIEnv,
    _this: JObject,
    message: JString,
) {
    let Some(message) = object(&mut env, &message) else {
        return;
    };
    if let Some((hub, _)) = running().as_ref() {
        hub.panel(&message);
    }
}

/// What the user does about the MCP servers.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_clak_android_NativeHub_servers(
    mut env: JNIEnv,
    _this: JObject,
    message: JString,
    done: JObject,
) {
    let (Some(message), Some(done)) = (object(&mut env, &message), callback(&mut env, done)) else {
        return;
    };
    match running().as_ref() {
        Some((hub, _)) => hub.servers(message, done),
        None => throw(&mut env, STOPPED),
    }
}

/// An app the hub asked for: `socket` is the hub's end, and becomes the hub's to close.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_clak_android_NativeHub_opened(
    mut env: JNIEnv,
    _this: JObject,
    id: JString,
    socket: jint,
) {
    // SAFETY: Kotlin detaches the descriptor for this call, so nobody else owns it.
    let socket = unsafe { OwnedFd::from_raw_fd(socket) };
    if let Some(id) = text(&mut env, &id)
        && let Some((hub, _)) = running().as_ref()
    {
        hub.opened(&id, Ok(socket));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_clak_android_NativeHub_refused(
    mut env: JNIEnv,
    _this: JObject,
    id: JString,
    why: JString,
) {
    if let (Some(id), Some(why)) = (text(&mut env, &id), text(&mut env, &why))
        && let Some((hub, _)) = running().as_ref()
    {
        hub.opened(&id, Err(why));
    }
}

/// What the user does about remote access.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_clak_android_NativeHub_remote(
    mut env: JNIEnv,
    _this: JObject,
    message: JString,
) {
    let Some(message) = object(&mut env, &message) else {
        return;
    };
    match running().as_ref() {
        Some((hub, _)) => hub.remote(&message),
        None => throw(&mut env, STOPPED),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_clak_android_NativeHub_version(
    env: JNIEnv,
    _this: JObject,
) -> jstring {
    // On failure an exception is pending, and null is what Kotlin never sees.
    env.new_string(crate::version())
        .map_or(std::ptr::null_mut(), |text| text.into_raw())
}
