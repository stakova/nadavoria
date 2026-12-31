//! The border to Java: `io.github.stakova.nadavoria.Bridge`. What Java calls runs on Android's main thread, so
//! it returns at once; what Rust calls may come from any thread.

use std::{
    ffi::c_void,
    panic::catch_unwind,
    sync::{Mutex, OnceLock, PoisonError, mpsc},
};

use jni::{
    Env, EnvUnowned, JValue, JavaVM, NativeMethod,
    errors::{LogErrorAndDefault, Result},
    jni_sig, jni_str,
    objects::{JByteArray, JClass, JIntArray, JString},
    refs::{Global, Reference},
    sys,
};

use crate::{
    error::{Error, Result as AppResult},
    log,
    os::{Playing, Site, heard},
};

static CLASS: OnceLock<Global<JClass<'static>>> = OnceLock::new();

/// Java's `System.loadLibrary` calls this. Only here does `FindClass` see the app's classes.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn JNI_OnLoad(vm: *mut sys::JavaVM, _: *mut c_void) -> sys::jint {
    // Safety: Java hands its own machine.
    let vm = unsafe { JavaVM::from_raw(vm) };
    let done: Result<()> = vm.attach_current_thread(|env| {
        let class = env.find_class(jni_str!("io/github/stakova/nadavoria/Bridge"))?;
        // Safety: each function has the signature that it is registered with.
        unsafe {
            let natives = [
                NativeMethod::from_raw_parts(jni_str!("action"), jni_str!("(IJ)V"), action as *mut c_void),
                NativeMethod::from_raw_parts(jni_str!("network"), jni_str!("(ZZ)V"), network as *mut c_void),
                NativeMethod::from_raw_parts(jni_str!("front"), jni_str!("()V"), front as *mut c_void),
                NativeMethod::from_raw_parts(
                    jni_str!("invited"),
                    jni_str!("(Ljava/lang/String;)V"),
                    invited as *mut c_void,
                ),
                NativeMethod::from_raw_parts(
                    jni_str!("signedIn"),
                    jni_str!("(ILjava/lang/String;)V"),
                    signed_in as *mut c_void,
                ),
            ];
            env.register_native_methods(&class, &natives)?;
        }
        let _ = CLASS.set(env.new_global_ref(&class)?);
        Ok(())
    });
    match done {
        Ok(()) => sys::JNI_VERSION_1_6,
        Err(_) => sys::JNI_ERR,
    }
}

extern "system" fn action(_: *mut sys::JNIEnv, _: sys::jclass, what: sys::jint, ms: sys::jlong) {
    let _ = catch_unwind(|| heard::action(what, ms));
}

extern "system" fn network(_: *mut sys::JNIEnv, _: sys::jclass, online: sys::jboolean, metered: sys::jboolean) {
    let _ = catch_unwind(|| heard::set_network(online, metered));
}

extern "system" fn front(_: *mut sys::JNIEnv, _: sys::jclass) {
    let _ = catch_unwind(heard::came_to_front);
}

extern "system" fn invited<'local>(mut env: EnvUnowned<'local>, _: JClass<'local>, link: JString<'local>) {
    env.with_env(|env| -> Result<()> {
        heard::set_invite(&link.try_to_string(env)?);
        Ok(())
    })
    .resolve::<LogErrorAndDefault>();
}

/// Who waits for a sign-in, and for which site.
type Waiting = (i32, mpsc::Sender<Option<String>>);
static WAITING: Mutex<Option<Waiting>> = Mutex::new(None);

fn waiting() -> std::sync::MutexGuard<'static, Option<Waiting>> {
    WAITING.lock().unwrap_or_else(PoisonError::into_inner)
}

extern "system" fn signed_in<'local>(
    mut env: EnvUnowned<'local>,
    _: JClass<'local>,
    site: sys::jint,
    cookies: JString<'local>,
) {
    env.with_env(|env| -> Result<()> {
        let cookies = if cookies.is_null() { None } else { Some(cookies.try_to_string(env)?) };
        if let Some((_, tell)) = waiting().take_if(|w| w.0 == site) {
            let _ = tell.send(cookies);
        }
        Ok(())
    })
    .resolve::<LogErrorAndDefault>();
}

/// Runs `f` with `Bridge`; nothing when Java failed, which the log then says.
fn call<T>(f: impl FnOnce(&mut Env, &JClass<'static>) -> Result<T>) -> Option<T> {
    let class = CLASS.get()?;
    let done = JavaVM::singleton().and_then(|vm| vm.attach_current_thread(|env| f(env, class)));
    done.map_err(|e| log::line(&format!("Android: {e}"))).ok()
}

/// Puts the song into the notification and the lock screen.
pub fn show(p: &Playing) {
    call(|env, class| {
        let (title, artist, album) = (env.new_string(p.title)?, env.new_string(p.artist)?, env.new_string(p.album)?);
        env.call_static_method(
            class,
            jni_str!("show"),
            jni_sig!("(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;ZZZJJ)V"),
            &[
                JValue::Object(&title),
                JValue::Object(&artist),
                JValue::Object(&album),
                JValue::Bool(p.playing),
                JValue::Bool(p.buffering),
                JValue::Bool(p.live),
                JValue::Long(p.position_ms),
                JValue::Long(p.duration_ms),
            ],
        )?;
        Ok(())
    });
}

/// The cover as RGB pixels, or none.
pub fn cover(picture: Option<(&[u8], u32, u32)>) {
    call(|env, class| {
        let sig = jni_sig!("([III)V");
        let Some((rgb, width, height)) = picture else {
            let none = JIntArray::null();
            env.call_static_method(
                class,
                jni_str!("cover"),
                sig,
                &[JValue::Object(&none), JValue::Int(0), JValue::Int(0)],
            )?;
            return Ok(());
        };
        let argb: Vec<i32> = rgb.chunks_exact(3).map(|p| i32::from_be_bytes([0xff, p[0], p[1], p[2]])).collect();
        let array = JIntArray::new(env, argb.len())?;
        array.set_region(env, 0, &argb)?;
        let args = [JValue::Object(&array), JValue::Int(width as i32), JValue::Int(height as i32)];
        env.call_static_method(class, jni_str!("cover"), sig, &args)?;
        Ok(())
    });
}

pub fn hide() {
    call(|env, class| env.call_static_method(class, jni_str!("hide"), jni_sig!("()V"), &[]).map(drop));
}

/// Keeps the screen on while true.
pub fn awake(on: bool) {
    call(|env, class| {
        env.call_static_method(class, jni_str!("awake"), jni_sig!("(Z)V"), &[JValue::Bool(on)]).map(drop)
    });
}

/// Leaves the app running behind the home screen.
pub fn background() {
    call(|env, class| env.call_static_method(class, jni_str!("background"), jni_sig!("()V"), &[]).map(drop));
}

fn text(name: &'static jni::strings::JNIStr, value: &str) -> Option<()> {
    call(|env, class| {
        let value = env.new_string(value)?;
        env.call_static_method(class, name, jni_sig!("(Ljava/lang/String;)V"), &[JValue::Object(&value)]).map(drop)
    })
}

/// Shows a page in the program that is for it.
pub fn open(what: &str) -> std::io::Result<()> {
    text(jni_str!("open"), what).ok_or_else(|| std::io::Error::other("Android did not take it."))
}

/// Lets the user choose whom to send it to.
pub fn share(what: &str) {
    text(jni_str!("share"), what);
}

/// Keeps a picture in the gallery, and lets the user choose whom to send it to. Says where it is.
pub fn keep_picture(name: &str, png: &[u8]) -> AppResult<String> {
    let kept = call(|env, class| {
        let (name, png) = (env.new_string(name)?, env.byte_array_from_slice(png)?);
        let args = [JValue::Object(&name), JValue::Object(&png)];
        env.call_static_method(class, jni_str!("keepPicture"), jni_sig!("(Ljava/lang/String;[B)Z"), &args)?.z()
    });
    if kept == Some(true) {
        Ok("Saved in your gallery.".into())
    } else {
        Err(Error::Refused("this phone did not take it. Saving pictures needs Android 10 or newer.".into()))
    }
}

/// Hands a downloaded update to Android, which asks the user itself.
pub fn install(apk: &std::path::Path) -> AppResult<()> {
    text(jni_str!("install"), &apk.to_string_lossy())
        .ok_or_else(|| Error::Refused("The update was not installed.".into()))
}

fn bytes(name: &'static jni::strings::JNIStr, of: &[u8]) -> Option<Vec<u8>> {
    call(|env, class| {
        let of = env.byte_array_from_slice(of)?;
        let got = env.call_static_method(class, name, jni_sig!("([B)[B"), &[JValue::Object(&of)])?.l()?;
        if got.is_null() {
            return Ok(None);
        }
        let got = env.cast_local::<JByteArray>(got)?;
        env.convert_byte_array(&got).map(Some)
    })
    .flatten()
}

/// Sealed with a key that stays in the phone's key store.
pub fn seal(plain: &[u8]) -> AppResult<Vec<u8>> {
    bytes(jni_str!("seal"), plain).ok_or_else(|| Error::Refused("Spotify's sign-in could not be kept.".into()))
}

pub fn unseal(sealed: &[u8]) -> AppResult<Vec<u8>> {
    bytes(jni_str!("unseal"), sealed)
        .ok_or_else(|| Error::Refused("Spotify's kept sign-in did not open; sign in again.".into()))
}

fn number(site: Site) -> i32 {
    match site {
        Site::YouTube => 0,
        Site::Spotify => 1,
    }
}

/// Opens the site's sign-in and waits for its cookies; `Cancelled` when it was closed. Blocks, so never on the
/// main thread; one at a time.
pub fn sign_in(site: Site) -> AppResult<String> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let (tell, told) = mpsc::channel();
    *waiting() = Some((number(site), tell));
    let asked = call(|env, class| {
        env.call_static_method(class, jni_str!("signIn"), jni_sig!("(I)V"), &[JValue::Int(number(site))]).map(drop)
    });
    if asked.is_none() {
        waiting().take();
        return Err(Error::Refused("The sign-in page did not open.".into()));
    }
    told.recv().ok().flatten().filter(|c| !c.is_empty()).ok_or(Error::Cancelled)
}

/// Deletes what the sign-in's browser kept.
pub fn forget(site: Site) {
    call(|env, class| {
        env.call_static_method(class, jni_str!("forget"), jni_sig!("(I)V"), &[JValue::Int(number(site))]).map(drop)
    });
}
