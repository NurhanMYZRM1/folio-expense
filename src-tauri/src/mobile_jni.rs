//! Android JNI entry points. The native module owns the Android Keystore;
//! financial commands still use exactly the same guarded C ABI as iOS.
use crate::{
    error::{AppError, Result},
    ffi,
};
use jni::{
    errors::LogErrorAndDefault,
    jni_sig, jni_str,
    objects::{Global, JClass, JObject, JString, JValue},
    Env, EnvUnowned, JavaVM,
};
use std::{
    ffi::{CStr, CString},
    sync::OnceLock,
};
use zeroize::Zeroizing;

static VAULT: OnceLock<Global<JClass<'static>>> = OnceLock::new();

fn credential_error() -> AppError {
    AppError::new(
        "CredentialError",
        "The Android credential store is unavailable. Offline extraction remains available.",
    )
}
fn with_vault<T>(f: impl FnOnce(&mut Env<'_>, &JClass<'_>) -> jni::errors::Result<T>) -> Result<T> {
    let class = VAULT.get().ok_or_else(credential_error)?;
    // jni 0.22 attaches (or reuses) the thread. Clear a raised exception here:
    // left for the attach guard, it calls getMessage()/getStackTrace() on the
    // throwable, and if those throw too the new exception stays pending across
    // the Rust command boundary.
    JavaVM::singleton()
        .and_then(|vm| {
            vm.attach_current_thread(|env| {
                let result = f(env, class);
                if env.exception_check() {
                    env.exception_clear();
                    return Err(jni::errors::Error::JavaException);
                }
                result
            })
        })
        .map_err(|_| credential_error())
}
pub fn get_secret() -> Result<Option<Zeroizing<String>>> {
    with_vault(|env, class| {
        let value = env
            .call_static_method(
                class,
                jni_str!("readSecret"),
                jni_sig!("()Ljava/lang/String;"),
                &[],
            )?
            .l()?;
        if value.is_null() {
            return Ok(None);
        }
        let value = JString::cast_local(env, value)?;
        Ok(Some(Zeroizing::new(value.try_to_string(env)?)))
    })
}
pub fn set_secret(value: &str) -> Result<()> {
    with_vault(|env, class| {
        let value = JObject::from(env.new_string(value)?);
        env.call_static_method(
            class,
            jni_str!("writeSecret"),
            jni_sig!("(Ljava/lang/String;)V"),
            &[JValue::Object(&value)],
        )?;
        Ok(())
    })
}
pub fn delete_secret() -> Result<()> {
    with_vault(|env, class| {
        env.call_static_method(class, jni_str!("deleteSecret"), jni_sig!("()V"), &[])?;
        Ok(())
    })
}
// The guarded C ABI runs outside any `with_env` closure: its credential calls
// attach through `with_vault`, and a nested Env reference would be rejected.
fn take<'l>(env: &mut Env<'l>, ptr: *mut std::ffi::c_char) -> jni::errors::Result<JObject<'l>> {
    // SAFETY: only guarded C ABI results, whose allocation is freed below.
    let response = unsafe { CStr::from_ptr(ptr) }
        .to_string_lossy()
        .into_owned();
    unsafe { ffi::folio_string_free(ptr) };
    Ok(env.new_string(response)?.into())
}
fn argument(env: &mut Env<'_>, s: &JString<'_>) -> Option<CString> {
    CString::new(s.try_to_string(env).ok()?).ok()
}
#[no_mangle]
pub extern "system" fn Java_expo_modules_foliocore_NativeCore_open<'l>(
    mut env: EnvUnowned<'l>,
    class: JClass<'l>,
    root: JString<'l>,
) -> JObject<'l> {
    let root = env
        .with_env(|env| {
            if let Ok(class) = env.new_global_ref(&class) {
                let _ = VAULT.set(class);
            }
            Ok::<_, jni::errors::Error>(argument(env, &root))
        })
        .resolve::<LogErrorAndDefault>();
    let response =
        unsafe { ffi::folio_open(root.as_ref().map_or(std::ptr::null(), |s| s.as_ptr())) };
    env.with_env(|env| take(env, response))
        .resolve::<LogErrorAndDefault>()
}
#[no_mangle]
pub extern "system" fn Java_expo_modules_foliocore_NativeCore_invoke<'l>(
    mut env: EnvUnowned<'l>,
    _class: JClass<'l>,
    command: JString<'l>,
    args: JString<'l>,
) -> JObject<'l> {
    let (command, args) = env
        .with_env(|env| {
            Ok::<_, jni::errors::Error>((argument(env, &command), argument(env, &args)))
        })
        .resolve::<LogErrorAndDefault>();
    let response = unsafe {
        ffi::folio_invoke(
            command.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            args.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
        )
    };
    env.with_env(|env| take(env, response))
        .resolve::<LogErrorAndDefault>()
}
