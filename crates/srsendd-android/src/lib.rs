//! The bridge between the srsendd Android app and `srsendd-core`.
//!
//! No transfer logic is here. The Kotlin class `id.sentrixgroup.srsendd.Native`
//! declares the functions below as `external`; each one forwards to
//! [`engine::Engine`], which holds all the behaviour and is tested without a
//! JVM. Nothing may cross the border uncaught: a Rust panic is caught and
//! becomes a failure value, a Java exception thrown by the listener is cleared.
//!
//! The ticket and the secret of a trusted device go only to the listener. They
//! are never logged here.

pub mod engine;

use std::fs::File;
#[cfg(unix)]
use std::os::fd::FromRawFd;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;

use jni::objects::{
    GlobalRef, JByteArray, JClass, JLongArray, JObject, JObjectArray, JString, JValue,
};
use jni::sys::{jboolean, jint, jlong, jstring};
use jni::{JNIEnv, JavaVM};
use srsendd_core::nearby::PairSecret;
use srsendd_core::{Content, Network, Relay};

use crate::engine::{Callback, Engine, Flat, item};

/// The listener the app gives: `onEvent(handle, kind, text, extra, a, b)` and
/// `onSecret(handle, secret)`.
struct Listener {
    vm: JavaVM,
    target: GlobalRef,
}

impl Callback for Listener {
    fn event(&self, handle: i64, event: Flat) {
        // A thread of the engine, attached once and kept: it does nothing but
        // deliver events.
        let Ok(mut env) = self.vm.attach_current_thread_permanently() else {
            return;
        };
        let _ = catch_unwind(AssertUnwindSafe(|| {
            let text = jstr(&mut env, event.text.as_deref());
            let extra = jstr(&mut env, event.extra.as_deref());
            let _ = env.call_method(
                &self.target,
                "onEvent",
                "(JILjava/lang/String;Ljava/lang/String;JJ)V",
                &[
                    JValue::Long(handle),
                    JValue::Int(event.kind),
                    JValue::Object(&text),
                    JValue::Object(&extra),
                    JValue::Long(event.a),
                    JValue::Long(event.b),
                ],
            );
            // An exception of the app must not travel back into Rust.
            if env.exception_check().unwrap_or(false) {
                let _ = env.exception_clear();
            }
        }));
    }

    fn secret(&self, handle: i64, secret: PairSecret) {
        let Ok(mut env) = self.vm.attach_current_thread_permanently() else {
            return;
        };
        let _ = catch_unwind(AssertUnwindSafe(|| {
            if let Ok(bytes) = env.byte_array_from_slice(&secret.to_bytes()) {
                let _ = env.call_method(
                    &self.target,
                    "onSecret",
                    "(J[B)V",
                    &[JValue::Long(handle), JValue::Object(&bytes)],
                );
            }
            if env.exception_check().unwrap_or(false) {
                let _ = env.exception_clear();
            }
        }));
    }
}

/// A Java string for `t`, or null.
fn jstr<'local>(env: &mut JNIEnv<'local>, t: Option<&str>) -> JObject<'local> {
    match t {
        Some(t) => match env.new_string(t) {
            Ok(s) => JObject::from(s),
            Err(_) => JObject::null(),
        },
        None => JObject::null(),
    }
}

/// Runs `body`; a panic becomes `fallback`.
fn guard<T>(fallback: T, body: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(body)).unwrap_or(fallback)
}

fn string(env: &mut JNIEnv, s: &JString) -> Option<String> {
    env.get_string(s).ok().map(Into::into)
}

/// Remembers the JVM and the application context for iroh's DNS settings, and
/// starts the engine. Call once, before the first transfer.
///
/// Returns false when something is wrong; the app then still works, with
/// public DNS.
#[unsafe(no_mangle)]
pub extern "system" fn Java_id_sentrixgroup_srsendd_Native_init(
    env: JNIEnv,
    _class: JClass,
    context: JObject,
) -> jboolean {
    guard(0, || {
        let Ok(vm) = env.get_java_vm() else { return 0 };
        let Ok(global) = env.new_global_ref(&context) else {
            return 0;
        };
        #[cfg(target_os = "android")]
        // SAFETY: `vm` is the process's JavaVM, valid for the life of the
        // process, and `global` is a JNI global reference to the application
        // context. iroh keeps both pointers, so the reference is leaked on
        // purpose below and never freed.
        unsafe {
            iroh::dns::install_android_jni_context(
                vm.get_java_vm_pointer().cast(),
                global.as_obj().as_raw().cast(),
            );
        }
        #[cfg(not(target_os = "android"))]
        let _ = &vm;
        std::mem::forget(global);
        let _ = Engine::global();
        1
    })
}

/// The version of the core, for the About line.
#[unsafe(no_mangle)]
pub extern "system" fn Java_id_sentrixgroup_srsendd_Native_version(
    env: JNIEnv,
    _class: JClass,
) -> jstring {
    guard(std::ptr::null_mut(), || {
        env.new_string(srsendd_core::VERSION_TEXT)
            .map_or(std::ptr::null_mut(), JString::into_raw)
    })
}

fn listener(env: &mut JNIEnv, object: &JObject) -> Option<Arc<dyn Callback>> {
    let vm = env.get_java_vm().ok()?;
    let target = env.new_global_ref(object).ok()?;
    Some(Arc::new(Listener { vm, target }))
}

/// A folder or file list for the sender, from three parallel arrays.
fn listed(
    env: &mut JNIEnv,
    opener: &JObject,
    paths: &JObjectArray,
    sizes: &JLongArray,
    mtimes: &JLongArray,
) -> Option<Content> {
    let count = usize::try_from(env.get_array_length(paths).ok()?).ok()?;
    let mut size = vec![0i64; count];
    let mut mtime = vec![0i64; count];
    env.get_long_array_region(sizes, 0, &mut size).ok()?;
    env.get_long_array_region(mtimes, 0, &mut mtime).ok()?;
    let vm = Arc::new(env.get_java_vm().ok()?);
    let opener = env.new_global_ref(opener).ok()?;
    let mut items = Vec::with_capacity(count);
    for index in 0..count {
        let name: JString = env
            .get_object_array_element(paths, i32::try_from(index).ok()?)
            .ok()?
            .into();
        let name = string(env, &name)?;
        let (vm, opener) = (Arc::clone(&vm), opener.clone());
        let at = jint::try_from(index).ok()?;
        items.push(item(name, size[index], mtime[index], move || {
            open(&vm, &opener, at)
        }));
    }
    Some(Content::Items(items))
}

/// Asks the app for the file `index`, as a descriptor it gives up.
fn open(vm: &JavaVM, opener: &GlobalRef, index: jint) -> std::io::Result<File> {
    let fail = |what: &str| std::io::Error::other(what.to_string());
    let mut env = vm
        .attach_current_thread()
        .map_err(|_| fail("cannot reach the app"))?;
    let fd = env
        .call_method(opener, "open", "(I)I", &[JValue::Int(index)])
        .and_then(|v| v.i());
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
        return Err(fail("the app could not open the file"));
    }
    let Ok(fd) = fd else {
        return Err(fail("the app could not open the file"));
    };
    descriptor(fd).ok_or_else(|| fail("the app could not open the file"))
}

/// The file behind a descriptor the app gave up.
#[cfg(unix)]
fn descriptor(fd: jint) -> Option<File> {
    if fd < 0 {
        return None;
    }
    // SAFETY: the app returns a descriptor it detached from its
    // `ParcelFileDescriptor` (`detachFd`), so nothing else owns or closes it,
    // and it is open. Ownership passes to this `File`.
    Some(unsafe { File::from_raw_fd(fd) })
}

/// Descriptors are an Android and Linux thing; the bridge only builds on other
/// systems so that the workspace does.
#[cfg(not(unix))]
fn descriptor(_fd: jint) -> Option<File> {
    None
}

/// How a transfer finds the other side. `only`: the address of this device in a
/// network that the two devices made for themselves. Then nothing else is used:
/// no relay, no router and no other network. `None` when that is no address.
fn route(only: Option<&str>) -> Option<(Relay, Network)> {
    let Some(only) = only else {
        return Some((Relay::Default, Network::default()));
    };
    let network = Network {
        mdns: false,
        port_mapping: false,
        only: Some(only.parse().ok()?),
    };
    Some((Relay::Off, network))
}

/// The same for a Java string or null.
fn route_of(env: &mut JNIEnv, only: &JString) -> Option<(Relay, Network)> {
    if only.is_null() {
        return route(None);
    }
    route(Some(&string(env, only)?))
}

/// Offers files or a text and waits for a receiver; returns a handle, or 0 when
/// the arguments are not usable. `text` set means a text; else the arrays list
/// the files (a negative size is an empty folder) and `opener.open(index)`
/// returns a detached file descriptor. `only`: see [`route`].
#[unsafe(no_mangle)]
pub extern "system" fn Java_id_sentrixgroup_srsendd_Native_startSend(
    mut env: JNIEnv,
    _class: JClass,
    callback: JObject,
    opener: JObject,
    paths: JObjectArray,
    sizes: JLongArray,
    mtimes: JLongArray,
    text: JString,
    only: JString,
) -> jlong {
    guard(0, || {
        let Some(cb) = listener(&mut env, &callback) else {
            return 0;
        };
        let content = if text.as_raw().is_null() {
            let Some(c) = listed(&mut env, &opener, &paths, &sizes, &mtimes) else {
                return 0;
            };
            c
        } else {
            let Some(t) = string(&mut env, &text) else {
                return 0;
            };
            Content::Text(t)
        };
        let Some((relay, network)) = route_of(&mut env, &only) else {
            return 0;
        };
        Engine::global().start_send(content, relay, network, cb)
    })
}

/// Dials the sender of `ticket`; returns a handle, or 0 for unusable arguments.
/// Nothing is written before the offer is answered with true. `only`: see [`route`].
#[unsafe(no_mangle)]
pub extern "system" fn Java_id_sentrixgroup_srsendd_Native_startReceive(
    mut env: JNIEnv,
    _class: JClass,
    callback: JObject,
    ticket: JString,
    out: JString,
    data: JString,
    only: JString,
) -> jlong {
    guard(0, || {
        let Some(cb) = listener(&mut env, &callback) else {
            return 0;
        };
        let (Some(ticket), Some(out), Some(data)) = (
            string(&mut env, &ticket),
            string(&mut env, &out),
            string(&mut env, &data),
        ) else {
            return 0;
        };
        let Some((relay, network)) = route_of(&mut env, &only) else {
            return 0;
        };
        Engine::global().start_receive(
            ticket,
            PathBuf::from(out),
            PathBuf::from(data),
            relay,
            network,
            cb,
        )
    })
}

/// The receiver's answer to an offer.
#[unsafe(no_mangle)]
pub extern "system" fn Java_id_sentrixgroup_srsendd_Native_answer(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    accept: jboolean,
) {
    guard((), || Engine::global().answer(handle, accept != 0));
}

/// Stops a transfer.
#[unsafe(no_mangle)]
pub extern "system" fn Java_id_sentrixgroup_srsendd_Native_stop(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    guard((), || Engine::global().stop(handle));
}

/// Frees a sender's transfer for another device.
#[unsafe(no_mangle)]
pub extern "system" fn Java_id_sentrixgroup_srsendd_Native_release(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    guard((), || Engine::global().release(handle));
}

/// Holds a sender while its person is asked something, or lets it go on. While
/// it is held it sends nothing; the transfer is not over.
#[unsafe(no_mangle)]
pub extern "system" fn Java_id_sentrixgroup_srsendd_Native_hold(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    held: jboolean,
) {
    guard((), || Engine::global().hold(handle, held != 0));
}

/// What this device calls itself in the transfers that start from now on; null
/// for no name. The other side sees it.
#[unsafe(no_mangle)]
pub extern "system" fn Java_id_sentrixgroup_srsendd_Native_deviceName(
    mut env: JNIEnv,
    _class: JClass,
    name: JString,
) {
    guard((), || {
        let name = if name.as_raw().is_null() {
            None
        } else {
            string(&mut env, &name)
        };
        Engine::global().set_name(name);
    });
}

/// The system reported a new network (`ConnectivityManager`).
#[unsafe(no_mangle)]
pub extern "system" fn Java_id_sentrixgroup_srsendd_Native_networkChanged(
    _env: JNIEnv,
    _class: JClass,
) {
    guard((), || Engine::global().network_changed());
}

/// The secrets of the trusted devices, in the order of the app's list. `None`
/// when one is not 32 bytes: leaving it out would move the places of the rest.
fn secrets(env: &mut JNIEnv, known: &JObjectArray) -> Option<Vec<PairSecret>> {
    let count = env.get_array_length(known).ok()?;
    let mut all = Vec::new();
    for index in 0..count {
        let one: JByteArray = env.get_object_array_element(known, index).ok()?.into();
        let bytes = env.convert_byte_array(&one).ok()?;
        all.push(PairSecret::from_bytes(bytes.try_into().ok()?));
        let _ = env.delete_local_ref(one);
    }
    Some(all)
}

/// Nearby, receiver: announces this device to senders on the same network.
/// `known` has the secret of each trusted device. Returns a handle for
/// `nearStop`, or 0 for unusable arguments.
#[unsafe(no_mangle)]
pub extern "system" fn Java_id_sentrixgroup_srsendd_Native_nearVisible(
    mut env: JNIEnv,
    _class: JClass,
    callback: JObject,
    known: JObjectArray,
) -> jlong {
    guard(0, || {
        let Some(cb) = listener(&mut env, &callback) else {
            return 0;
        };
        let Some(known) = secrets(&mut env, &known) else {
            return 0;
        };
        Engine::global().near_visible(cb, known)
    })
}

/// Nearby, sender: looks for receivers on the same network. `known` and the
/// handle are as for `nearVisible`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_id_sentrixgroup_srsendd_Native_nearFind(
    mut env: JNIEnv,
    _class: JClass,
    callback: JObject,
    known: JObjectArray,
) -> jlong {
    guard(0, || {
        let Some(cb) = listener(&mut env, &callback) else {
            return 0;
        };
        let Some(known) = secrets(&mut env, &known) else {
            return 0;
        };
        Engine::global().near_find(cb, known)
    })
}

/// Nearby, sender: the person tapped the device with this id.
#[unsafe(no_mangle)]
pub extern "system" fn Java_id_sentrixgroup_srsendd_Native_nearAsk(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    id: JString,
) {
    guard((), || {
        if let Some(id) = string(&mut env, &id) {
            Engine::global().near_ask(handle, id);
        }
    });
}

/// Nearby, sender: the codes are the same and `ticket` is handed over, or
/// (null) they differ and nothing is.
#[unsafe(no_mangle)]
pub extern "system" fn Java_id_sentrixgroup_srsendd_Native_nearAnswer(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    ticket: JString,
) {
    guard((), || {
        let ticket = if ticket.is_null() {
            None
        } else {
            string(&mut env, &ticket)
        };
        Engine::global().near_answer(handle, ticket);
    });
}

/// Nearby: ends a search or an announcement.
#[unsafe(no_mangle)]
pub extern "system" fn Java_id_sentrixgroup_srsendd_Native_nearStop(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    guard((), || Engine::global().near_stop(handle));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_transfer_in_a_network_of_its_own_uses_nothing_else() {
        let (relay, network) = route(Some("192.0.2.1")).unwrap();
        assert_eq!(relay, Relay::Off);
        assert!(!network.mdns && !network.port_mapping);
        assert_eq!(network.only, Some("192.0.2.1".parse().unwrap()));
        assert_eq!(route(None), Some((Relay::Default, Network::default())));
        // Never the usual way instead of the one that was asked for.
        assert_eq!(route(Some("")), None);
    }
}
