use anyhow::{Result, anyhow};

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use core::ffi::c_void;
    use std::ptr;

    type OSStatus = i32;
    type CFTypeRef = *const c_void;
    type CFStringRef = *const c_void;
    type CFDataRef = *const c_void;
    type CFDictionaryRef = *const c_void;
    type CFAllocatorRef = *const c_void;

    const ERR_SEC_SUCCESS: OSStatus = 0;
    const ERR_SEC_ITEM_NOT_FOUND: OSStatus = -25300;
    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

    #[link(name = "Security", kind = "framework")]
    unsafe extern "C" {
        static kSecClass: CFStringRef;
        static kSecClassGenericPassword: CFStringRef;
        static kSecAttrService: CFStringRef;
        static kSecAttrAccount: CFStringRef;
        static kSecValueData: CFStringRef;
        static kSecReturnData: CFStringRef;
        static kSecMatchLimit: CFStringRef;
        static kSecMatchLimitOne: CFStringRef;

        fn SecItemCopyMatching(query: CFDictionaryRef, result: *mut CFTypeRef) -> OSStatus;
        fn SecItemAdd(attributes: CFDictionaryRef, result: *mut CFTypeRef) -> OSStatus;
        fn SecItemDelete(query: CFDictionaryRef) -> OSStatus;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFBooleanTrue: CFTypeRef;
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;

        fn CFStringCreateWithBytes(
            alloc: CFAllocatorRef,
            bytes: *const u8,
            num_bytes: isize,
            encoding: u32,
            is_external: bool,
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

    const SERVICE_NAME: &str = "dev.beck.launcher";

    unsafe fn cf_string(s: &str) -> CFStringRef {
        unsafe {
            CFStringCreateWithBytes(
                ptr::null(),
                s.as_ptr(),
                s.len() as isize,
                K_CF_STRING_ENCODING_UTF8,
                false,
            )
        }
    }

    pub fn keychain_get(account: &str) -> Result<Option<Vec<u8>>> {
        unsafe {
            let service = cf_string(SERVICE_NAME);
            let acct = cf_string(account);
            let keys = [
                kSecClass as CFTypeRef,
                kSecAttrService as CFTypeRef,
                kSecAttrAccount as CFTypeRef,
                kSecReturnData as CFTypeRef,
                kSecMatchLimit as CFTypeRef,
            ];
            let values = [
                kSecClassGenericPassword as CFTypeRef,
                service as CFTypeRef,
                acct as CFTypeRef,
                kCFBooleanTrue,
                kSecMatchLimitOne as CFTypeRef,
            ];
            let query = CFDictionaryCreate(
                ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                keys.len() as isize,
                &kCFTypeDictionaryKeyCallBacks as *const c_void,
                &kCFTypeDictionaryValueCallBacks as *const c_void,
            );

            let mut out: CFTypeRef = ptr::null();
            let status = SecItemCopyMatching(query, &mut out);
            CFRelease(query);
            CFRelease(service);
            CFRelease(acct);

            if status == ERR_SEC_ITEM_NOT_FOUND {
                return Ok(None);
            }
            if status != ERR_SEC_SUCCESS {
                return Err(anyhow!("macOS Keychain lookup failed (OSStatus {status})"));
            }
            if out.is_null() {
                return Ok(None);
            }
            let len = CFDataGetLength(out) as usize;
            let ptr = CFDataGetBytePtr(out);
            let bytes = std::slice::from_raw_parts(ptr, len).to_vec();
            CFRelease(out);
            Ok(Some(bytes))
        }
    }

    pub fn keychain_set(account: &str, secret: &[u8]) -> Result<()> {
        unsafe {
            let service = cf_string(SERVICE_NAME);
            let acct = cf_string(account);
            let data = CFDataCreate(ptr::null(), secret.as_ptr(), secret.len() as isize);

            // Delete existing item first to upsert cleanly without stale ACL conflicts
            let del_keys = [
                kSecClass as CFTypeRef,
                kSecAttrService as CFTypeRef,
                kSecAttrAccount as CFTypeRef,
            ];
            let del_values = [
                kSecClassGenericPassword as CFTypeRef,
                service as CFTypeRef,
                acct as CFTypeRef,
            ];
            let del_query = CFDictionaryCreate(
                ptr::null(),
                del_keys.as_ptr(),
                del_values.as_ptr(),
                del_keys.len() as isize,
                &kCFTypeDictionaryKeyCallBacks as *const c_void,
                &kCFTypeDictionaryValueCallBacks as *const c_void,
            );
            let _ = SecItemDelete(del_query);
            CFRelease(del_query);

            let add_keys = [
                kSecClass as CFTypeRef,
                kSecAttrService as CFTypeRef,
                kSecAttrAccount as CFTypeRef,
                kSecValueData as CFTypeRef,
            ];
            let add_values = [
                kSecClassGenericPassword as CFTypeRef,
                service as CFTypeRef,
                acct as CFTypeRef,
                data as CFTypeRef,
            ];
            let add_query = CFDictionaryCreate(
                ptr::null(),
                add_keys.as_ptr(),
                add_values.as_ptr(),
                add_keys.len() as isize,
                &kCFTypeDictionaryKeyCallBacks as *const c_void,
                &kCFTypeDictionaryValueCallBacks as *const c_void,
            );

            let status = SecItemAdd(add_query, ptr::null_mut());
            CFRelease(add_query);
            CFRelease(data);
            CFRelease(service);
            CFRelease(acct);

            if status != ERR_SEC_SUCCESS {
                return Err(anyhow!("macOS Keychain store failed (OSStatus {status})"));
            }
            Ok(())
        }
    }
}

pub fn keychain_get(account: &str) -> Result<Option<Vec<u8>>> {
    #[cfg(target_os = "macos")]
    {
        mac::keychain_get(account)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = account;
        Ok(None)
    }
}

pub fn keychain_set(account: &str, secret: &[u8]) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        mac::keychain_set(account, secret)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (account, secret);
        Err(anyhow!("keychain unsupported on this platform"))
    }
}
