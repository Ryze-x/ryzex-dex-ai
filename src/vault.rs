use anyhow::{anyhow, Result};
use base64::Engine as _;

const DPAPI_PREFIX: &str = "dpapi:v1:";

#[cfg(windows)]
mod win_dpapi {
    use super::*;
    use std::ffi::c_void;
    use std::ptr;

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x01;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(hmem: *mut c_void) -> *mut c_void;
    }

    pub fn protect(plain: &[u8]) -> Result<Vec<u8>> {
        let mut input = plain.to_vec();
        let in_blob = DataBlob {
            cb_data: input.len() as u32,
            pb_data: input.as_mut_ptr(),
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &in_blob,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            return Err(anyhow!("DPAPI CryptProtectData failed"));
        }
        let slice = unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize) };
        let result = slice.to_vec();
        unsafe {
            LocalFree(out_blob.pb_data as *mut c_void);
        }
        Ok(result)
    }

    pub fn unprotect(cipher: &[u8]) -> Result<Vec<u8>> {
        let mut input = cipher.to_vec();
        let in_blob = DataBlob {
            cb_data: input.len() as u32,
            pb_data: input.as_mut_ptr(),
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &in_blob,
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            return Err(anyhow!("DPAPI CryptUnprotectData failed"));
        }
        let slice = unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize) };
        let result = slice.to_vec();
        unsafe {
            LocalFree(out_blob.pb_data as *mut c_void);
        }
        Ok(result)
    }
}

/// Encrypt a credential string at rest using Windows DPAPI (CurrentUser scope).
/// Already-encrypted strings (`dpapi:v1:...`) or empty strings are returned unchanged.
pub fn encrypt_secret(plain: &str) -> Result<String> {
    let trimmed = plain.trim();
    if trimmed.is_empty() || trimmed.starts_with(DPAPI_PREFIX) {
        return Ok(trimmed.to_string());
    }
    #[cfg(windows)]
    {
        let protected = win_dpapi::protect(trimmed.as_bytes())?;
        let b64 = base64::engine::general_purpose::STANDARD.encode(protected);
        Ok(format!("{DPAPI_PREFIX}{b64}"))
    }
    #[cfg(not(windows))]
    {
        Ok(trimmed.to_string())
    }
}

/// Decrypt a stored credential string. Legacy plaintext values pass through for backward compatibility.
pub fn decrypt_secret(stored: &str) -> Result<String> {
    let trimmed = stored.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if let Some(b64) = trimmed.strip_prefix(DPAPI_PREFIX) {
        #[cfg(windows)]
        {
            let cipher = base64::engine::general_purpose::STANDARD
                .decode(b64)
                .map_err(|e| anyhow!("invalid dpapi base64: {e}"))?;
            let plain = win_dpapi::unprotect(&cipher)?;
            return String::from_utf8(plain).map_err(|e| anyhow!("invalid utf8 secret: {e}"));
        }
        #[cfg(not(windows))]
        {
            let _ = b64;
            return Err(anyhow!("DPAPI decryption is only available on Windows"));
        }
    }
    Ok(trimmed.to_string())
}

pub fn is_encrypted(stored: &str) -> bool {
    stored.trim().starts_with(DPAPI_PREFIX)
}

/// Mask a plaintext secret for safe UI display (never exposes full key/token).
pub fn mask_secret(plain: &str) -> String {
    let t = plain.trim();
    if t.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = t.chars().collect();
    if chars.len() <= 8 {
        return "••••••••".to_string();
    }
    let head: String = chars.iter().take(4).collect();
    let tail: String = chars.iter().skip(chars.len() - 4).collect();
    format!("{head}••••{tail}")
}
