//! Cross-platform OS credential storage.
//!
//! - macOS: Keychain (`security` CLI)
//! - iOS: Native `Security.framework` Keychain (`SecItemAdd`/`SecItemCopyMatching`/`SecItemDelete`)
//! - Windows: Windows Credential Manager (`advapi32.dll` `CredWriteW`/`CredReadW`/`CredDeleteW`)
//! - Linux: FreeDesktop Secret Service (`secret-tool`, password piped via stdin)
//! - Android: Hardware-backed `AndroidKeyStore` (AES-256-GCM) via `HyMobilePlugin`
//!
//! Secrets are never written to plaintext JSON files or passed to frontend views.

/// Human-readable name of the current platform's secure credential store.
pub const fn storage_label() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "macOS Keychain"
    }
    #[cfg(target_os = "ios")]
    {
        "iOS Keychain"
    }
    #[cfg(target_os = "windows")]
    {
        "Windows Credential Manager"
    }
    #[cfg(target_os = "linux")]
    {
        "System Keyring (Secret Service)"
    }
    #[cfg(target_os = "android")]
    {
        "Android Keystore"
    }
    #[cfg(not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "windows",
        target_os = "linux",
        target_os = "android"
    )))]
    {
        "OS Credential Storage"
    }
}

pub fn save_secret(service: &str, account: &str, secret: &str) -> Result<(), String> {
    let trimmed = secret.trim();
    if trimmed.is_empty() {
        return Err("API key cannot be empty".to_owned());
    }
    save_impl(service, account, trimmed)
}

pub fn read_secret(service: &str, account: &str) -> Option<String> {
    read_impl(service, account)
}

pub fn clear_secret(service: &str, account: &str) -> Result<(), String> {
    clear_impl(service, account)
}

#[cfg(target_os = "macos")]
fn save_impl(service: &str, account: &str, secret: &str) -> Result<(), String> {
    let status = crate::platform::command("security")
        .args([
            "add-generic-password",
            "-U",
            "-s",
            service,
            "-a",
            account,
            "-w",
            secret,
        ])
        .status()
        .map_err(|e| format!("Keychain error: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("Failed to save API key to macOS Keychain".to_owned())
    }
}

#[cfg(target_os = "macos")]
fn read_impl(service: &str, account: &str) -> Option<String> {
    let out = crate::platform::command("security")
        .args(["find-generic-password", "-s", service, "-a", account, "-w"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let key = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (!key.is_empty()).then_some(key)
}

#[cfg(target_os = "macos")]
fn clear_impl(service: &str, account: &str) -> Result<(), String> {
    let _ = crate::platform::command("security")
        .args(["delete-generic-password", "-s", service, "-a", account])
        .status();
    Ok(())
}

#[cfg(target_os = "windows")]
mod wincred {
    use std::ffi::c_void;

    const CRED_TYPE_GENERIC: u32 = 1;
    const CRED_PERSIST_LOCAL_MACHINE: u32 = 2;
    const CRED_MAX_CREDENTIAL_BLOB_SIZE: usize = 2560;
    const ERROR_NOT_FOUND: i32 = 1168;

    #[repr(C)]
    struct FILETIME {
        dw_low_date_time: u32,
        dw_high_date_time: u32,
    }

    #[repr(C)]
    struct CREDENTIALW {
        flags: u32,
        r#type: u32,
        target_name: *mut u16,
        comment: *mut u16,
        last_written: FILETIME,
        credential_blob_size: u32,
        credential_blob: *mut u8,
        persist: u32,
        attribute_count: u32,
        attributes: *mut c_void,
        target_alias: *mut u16,
        user_name: *mut u16,
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn CredWriteW(credential: *const CREDENTIALW, flags: u32) -> i32;
        fn CredReadW(
            target_name: *const u16,
            r#type: u32,
            flags: u32,
            credential: *mut *mut CREDENTIALW,
        ) -> i32;
        fn CredDeleteW(target_name: *const u16, r#type: u32, flags: u32) -> i32;
        fn CredFree(buffer: *mut c_void);
    }

    fn to_wide_nul(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn target_key(service: &str, account: &str) -> Vec<u16> {
        to_wide_nul(&format!("{service}/{account}"))
    }

    pub fn save(service: &str, account: &str, secret: &str) -> Result<(), String> {
        let blob = secret.as_bytes();
        if blob.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE {
            return Err("Secret exceeds Windows Credential Manager size limit (2560 bytes)".to_owned());
        }
        let mut target = target_key(service, account);
        let mut user = to_wide_nul(account);
        let mut blob_buf = blob.to_vec();
        let cred = CREDENTIALW {
            flags: 0,
            r#type: CRED_TYPE_GENERIC,
            target_name: target.as_mut_ptr(),
            comment: std::ptr::null_mut(),
            last_written: FILETIME {
                dw_low_date_time: 0,
                dw_high_date_time: 0,
            },
            credential_blob_size: blob_buf.len() as u32,
            credential_blob: blob_buf.as_mut_ptr(),
            persist: CRED_PERSIST_LOCAL_MACHINE,
            attribute_count: 0,
            attributes: std::ptr::null_mut(),
            target_alias: std::ptr::null_mut(),
            user_name: user.as_mut_ptr(),
        };
        let ok = unsafe { CredWriteW(&cred, 0) };
        if ok != 0 {
            Ok(())
        } else {
            Err(format!(
                "Failed to save API key to Windows Credential Manager ({})",
                std::io::Error::last_os_error()
            ))
        }
    }

    pub fn read(service: &str, account: &str) -> Option<String> {
        let target = target_key(service, account);
        let mut cred_ptr: *mut CREDENTIALW = std::ptr::null_mut();
        let ok = unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut cred_ptr) };
        if ok == 0 || cred_ptr.is_null() {
            return None;
        }
        let result = unsafe {
            let cred = &*cred_ptr;
            if cred.credential_blob.is_null() || cred.credential_blob_size == 0 {
                None
            } else {
                let bytes = std::slice::from_raw_parts(
                    cred.credential_blob,
                    cred.credential_blob_size as usize,
                );
                std::str::from_utf8(bytes)
                    .ok()
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
            }
        };
        unsafe { CredFree(cred_ptr.cast::<c_void>()) };
        result
    }

    pub fn clear(service: &str, account: &str) -> Result<(), String> {
        let target = target_key(service, account);
        let ok = unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) };
        if ok != 0 {
            return Ok(());
        }
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() == Some(ERROR_NOT_FOUND) {
            return Ok(());
        }
        Err(format!(
            "Failed to clear API key from Windows Credential Manager ({err})"
        ))
    }
}

#[cfg(target_os = "windows")]
fn save_impl(service: &str, account: &str, secret: &str) -> Result<(), String> {
    wincred::save(service, account, secret)
}

#[cfg(target_os = "windows")]
fn read_impl(service: &str, account: &str) -> Option<String> {
    wincred::read(service, account)
}

#[cfg(target_os = "windows")]
fn clear_impl(service: &str, account: &str) -> Result<(), String> {
    wincred::clear(service, account)
}

#[cfg(target_os = "linux")]
fn save_impl(service: &str, account: &str, secret: &str) -> Result<(), String> {
    use std::io::Write;
    use std::process::Stdio;

    let label = format!("Hy-dictionary ({account})");
    let mut child = crate::platform::command("secret-tool")
        .args([
            "store",
            "--label",
            &label,
            "service",
            service,
            "account",
            account,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                "OS keyring tool (secret-tool) not found. Install `libsecret-tools` and ensure GNOME Keyring or KWallet Secret Service is running.".to_owned()
            } else {
                format!("System Keyring error: {e}")
            }
        })?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(secret.as_bytes());
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("System Keyring I/O error: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        if stderr.is_empty() {
            Err("Failed to save API key to System Keyring (is GNOME Keyring / KWallet unlocked?).".to_owned())
        } else {
            Err(format!("Failed to save API key to System Keyring: {stderr}"))
        }
    }
}

#[cfg(target_os = "linux")]
fn read_impl(service: &str, account: &str) -> Option<String> {
    let out = crate::platform::command("secret-tool")
        .args(["lookup", "service", service, "account", account])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let key = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (!key.is_empty()).then_some(key)
}

#[cfg(target_os = "linux")]
fn clear_impl(service: &str, account: &str) -> Result<(), String> {
    let _ = crate::platform::command("secret-tool")
        .args(["clear", "service", service, "account", account])
        .status();
    Ok(())
}

#[cfg(target_os = "ios")]
mod ios_keychain {
    use std::ffi::c_void;

    type CFTypeRef = *const c_void;
    type CFAllocatorRef = *const c_void;
    type CFStringRef = *const c_void;
    type CFDataRef = *const c_void;
    type CFDictionaryRef = *const c_void;
    type CFBooleanRef = *const c_void;

    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
    const ERR_SEC_SUCCESS: i32 = 0;
    const ERR_SEC_ITEM_NOT_FOUND: i32 = -25300;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFBooleanTrue: CFBooleanRef;
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;

        fn CFStringCreateWithBytes(
            alloc: CFAllocatorRef,
            bytes: *const u8,
            num_bytes: isize,
            encoding: u32,
            is_external_representation: u8,
        ) -> CFStringRef;
        fn CFDataCreate(alloc: CFAllocatorRef, bytes: *const u8, length: isize) -> CFDataRef;
        fn CFDataGetLength(the_data: CFDataRef) -> isize;
        fn CFDataGetBytePtr(the_data: CFDataRef) -> *const u8;
        fn CFDictionaryCreate(
            allocator: CFAllocatorRef,
            keys: *const CFTypeRef,
            values: *const CFTypeRef,
            num_values: isize,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> CFDictionaryRef;
        fn CFRelease(cf: CFTypeRef);
    }

    #[link(name = "Security", kind = "framework")]
    unsafe extern "C" {
        static kSecClass: CFStringRef;
        static kSecClassGenericPassword: CFStringRef;
        static kSecAttrService: CFStringRef;
        static kSecAttrAccount: CFStringRef;
        static kSecValueData: CFStringRef;
        static kSecAttrAccessible: CFStringRef;
        static kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly: CFStringRef;
        static kSecReturnData: CFStringRef;
        static kSecMatchLimit: CFStringRef;
        static kSecMatchLimitOne: CFStringRef;

        fn SecItemAdd(attributes: CFDictionaryRef, result: *mut CFTypeRef) -> i32;
        fn SecItemCopyMatching(query: CFDictionaryRef, result: *mut CFTypeRef) -> i32;
        fn SecItemDelete(query: CFDictionaryRef) -> i32;
    }

    struct CfGuard(CFTypeRef);

    impl CfGuard {
        fn new(ptr: CFTypeRef) -> Option<Self> {
            (!ptr.is_null()).then_some(Self(ptr))
        }
        fn as_ptr(&self) -> CFTypeRef {
            self.0
        }
    }

    impl Drop for CfGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CFRelease(self.0) };
            }
        }
    }

    fn cf_string(s: &str) -> Option<CfGuard> {
        let ptr = unsafe {
            CFStringCreateWithBytes(
                std::ptr::null(),
                s.as_ptr(),
                s.len() as isize,
                K_CF_STRING_ENCODING_UTF8,
                0,
            )
        };
        CfGuard::new(ptr)
    }

    fn cf_data(bytes: &[u8]) -> Option<CfGuard> {
        let ptr = unsafe { CFDataCreate(std::ptr::null(), bytes.as_ptr(), bytes.len() as isize) };
        CfGuard::new(ptr)
    }

    fn cf_dict(keys: &[CFTypeRef], values: &[CFTypeRef]) -> Option<CfGuard> {
        debug_assert_eq!(keys.len(), values.len());
        let ptr = unsafe {
            CFDictionaryCreate(
                std::ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                keys.len() as isize,
                &kCFTypeDictionaryKeyCallBacks as *const c_void,
                &kCFTypeDictionaryValueCallBacks as *const c_void,
            )
        };
        CfGuard::new(ptr)
    }

    pub fn save(service: &str, account: &str, secret: &str) -> Result<(), String> {
        let _ = clear(service, account);
        let cf_svc = cf_string(service).ok_or_else(|| "iOS Keychain: failed to allocate service string".to_owned())?;
        let cf_acc = cf_string(account).ok_or_else(|| "iOS Keychain: failed to allocate account string".to_owned())?;
        let cf_val = cf_data(secret.as_bytes()).ok_or_else(|| "iOS Keychain: failed to allocate secret data".to_owned())?;

        let keys = unsafe {
            [
                kSecClass,
                kSecAttrService,
                kSecAttrAccount,
                kSecValueData,
                kSecAttrAccessible,
            ]
        };
        let vals = unsafe {
            [
                kSecClassGenericPassword,
                cf_svc.as_ptr(),
                cf_acc.as_ptr(),
                cf_val.as_ptr(),
                kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
            ]
        };
        let dict = cf_dict(&keys, &vals)
            .ok_or_else(|| "iOS Keychain: failed to allocate query dictionary".to_owned())?;

        let status = unsafe { SecItemAdd(dict.as_ptr(), std::ptr::null_mut()) };
        if status == ERR_SEC_SUCCESS {
            Ok(())
        } else {
            Err(format!("Failed to save API key to iOS Keychain (OSStatus {status})"))
        }
    }

    pub fn read(service: &str, account: &str) -> Option<String> {
        let cf_svc = cf_string(service)?;
        let cf_acc = cf_string(account)?;
        let keys = unsafe {
            [
                kSecClass,
                kSecAttrService,
                kSecAttrAccount,
                kSecReturnData,
                kSecMatchLimit,
            ]
        };
        let vals = unsafe {
            [
                kSecClassGenericPassword,
                cf_svc.as_ptr(),
                cf_acc.as_ptr(),
                kCFBooleanTrue,
                kSecMatchLimitOne,
            ]
        };
        let query = cf_dict(&keys, &vals)?;

        let mut result: CFTypeRef = std::ptr::null();
        let status = unsafe { SecItemCopyMatching(query.as_ptr(), &mut result) };
        if status != ERR_SEC_SUCCESS || result.is_null() {
            return None;
        }
        let guard = CfGuard::new(result)?;
        let len = unsafe { CFDataGetLength(guard.as_ptr()) };
        let ptr = unsafe { CFDataGetBytePtr(guard.as_ptr()) };
        if len <= 0 || ptr.is_null() {
            return None;
        }
        let bytes = unsafe { std::slice::from_raw_parts(ptr, len as usize) };
        std::str::from_utf8(bytes)
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
    }

    pub fn clear(service: &str, account: &str) -> Result<(), String> {
        let cf_svc = cf_string(service)
            .ok_or_else(|| "iOS Keychain: failed to allocate service string".to_owned())?;
        let cf_acc = cf_string(account)
            .ok_or_else(|| "iOS Keychain: failed to allocate account string".to_owned())?;
        let keys = unsafe { [kSecClass, kSecAttrService, kSecAttrAccount] };
        let vals = unsafe { [kSecClassGenericPassword, cf_svc.as_ptr(), cf_acc.as_ptr()] };
        let query = cf_dict(&keys, &vals)
            .ok_or_else(|| "iOS Keychain: failed to allocate query dictionary".to_owned())?;
        let status = unsafe { SecItemDelete(query.as_ptr()) };
        if status == ERR_SEC_SUCCESS || status == ERR_SEC_ITEM_NOT_FOUND {
            Ok(())
        } else {
            Err(format!("Failed to clear API key from iOS Keychain (OSStatus {status})"))
        }
    }
}

#[cfg(target_os = "ios")]
fn save_impl(service: &str, account: &str, secret: &str) -> Result<(), String> {
    ios_keychain::save(service, account, secret)
}

#[cfg(target_os = "ios")]
fn read_impl(service: &str, account: &str) -> Option<String> {
    ios_keychain::read(service, account)
}

#[cfg(target_os = "ios")]
fn clear_impl(service: &str, account: &str) -> Result<(), String> {
    ios_keychain::clear(service, account)
}

#[cfg(target_os = "android")]
fn save_impl(service: &str, account: &str, secret: &str) -> Result<(), String> {
    crate::mobile_bridge::android_save_secret(service, account, secret)
}

#[cfg(target_os = "android")]
fn read_impl(service: &str, account: &str) -> Option<String> {
    crate::mobile_bridge::android_read_secret(service, account)
}

#[cfg(target_os = "android")]
fn clear_impl(service: &str, account: &str) -> Result<(), String> {
    crate::mobile_bridge::android_clear_secret(service, account)
}

#[cfg(not(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux",
    target_os = "android"
)))]
fn save_impl(_service: &str, _account: &str, _secret: &str) -> Result<(), String> {
    Err("OS credential storage is not implemented on this platform".to_owned())
}

#[cfg(not(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux",
    target_os = "android"
)))]
fn read_impl(_service: &str, _account: &str) -> Option<String> {
    None
}

#[cfg(not(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "windows",
    target_os = "linux",
    target_os = "android"
)))]
fn clear_impl(_service: &str, _account: &str) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_secret_on_all_platforms() {
        assert!(save_secret("dev.hy.dictionary.test", "acct", "   ").is_err());
        assert!(!storage_label().is_empty());
    }
}
