//! Credentials belong to the current Windows user and are read only by the backend.

pub const MISSING: &str = "official_unavailable";
const INVALID: &str = "SoundCloud — проверьте Client ID и Client Secret приложения.";
const UNAVAILABLE: &str = "SoundCloud — хранилище учётных данных Windows недоступно.";
const REGISTRATION: &str = "SC-Client/SoundCloud";
const GRANT: &str = "SC-Client/SoundCloud/Session";
const IMPORTED: &str = "SC-Client/SoundCloud/ImportedSession";

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 256 && id.bytes().all(|c| c.is_ascii_graphic())
}

fn valid_secret(secret: &str) -> bool {
    !secret.is_empty() && secret.len() <= 1280 && secret.bytes().all(|c| c.is_ascii_graphic())
}

fn decode_registration(client: String, blob: &[u8]) -> Result<(String, String), &'static str> {
    let (pairs, remainder) = blob.as_chunks::<2>();
    if !remainder.is_empty() {
        return Err(INVALID);
    }
    let mut secret = char::decode_utf16(pairs.iter().copied().map(u16::from_le_bytes))
        .collect::<Result<String, _>>()
        .map_err(|_| INVALID)?;
    if secret.ends_with('\0') {
        secret.pop();
    }
    if !valid_id(&client) || !valid_secret(&secret) {
        return Err(INVALID);
    }
    Ok((client, secret))
}

pub fn configured() -> Result<bool, &'static str> {
    match registration() {
        Ok(_) => Ok(true),
        Err(MISSING | INVALID) => Ok(false),
        Err(error) => Err(error),
    }
}

pub fn registration() -> Result<(String, String), &'static str> {
    let (client, blob) = platform::read(REGISTRATION)?.ok_or(MISSING)?;
    decode_registration(client, &blob)
}

pub fn save_registration(client: &str, secret: &str) -> Result<(), &'static str> {
    if !valid_id(client) || !valid_secret(secret) {
        return Err(INVALID);
    }
    // This encoding also works with entries made directly in Credential Manager.
    let encoded = secret.encode_utf16().flat_map(u16::to_le_bytes).collect();
    platform::write(REGISTRATION, client, encoded)
}

pub fn saved_grant(client: &str) -> Result<Option<String>, &'static str> {
    let Some((owner, value)) = platform::read(GRANT)? else {
        return Ok(None);
    };
    if owner != client || value.is_empty() {
        return Ok(None);
    }
    String::from_utf8(value).map(Some).map_err(|_| UNAVAILABLE)
}

pub fn remember_grant(client: &str, refresh: &str) -> bool {
    if refresh.is_empty() || platform::write(GRANT, client, refresh.as_bytes().to_vec()).is_err() {
        let _ = clear_grant();
        return false;
    }
    true
}

pub fn clear_grant() -> Result<(), &'static str> {
    platform::delete(GRANT)
}

pub fn imported_token() -> Result<Option<String>, &'static str> {
    let Some((_, value)) = platform::read(IMPORTED)? else {
        return Ok(None);
    };
    String::from_utf8(value).map(Some).map_err(|_| UNAVAILABLE)
}

pub fn remember_access(token: &str) -> bool {
    platform::write(IMPORTED, "OAuth", token.as_bytes().to_vec()).is_ok()
}

pub fn clear_imported() -> Result<(), &'static str> {
    platform::delete(IMPORTED)
}

#[cfg(windows)]
mod platform {
    use super::UNAVAILABLE;
    use windows_sys::Win32::{
        Foundation::{GetLastError, ERROR_NOT_FOUND},
        Security::Credentials::{
            CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW,
            CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
        },
    };

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain([0]).collect()
    }

    pub fn read(name: &str) -> Result<Option<(String, Vec<u8>)>, &'static str> {
        let name = wide(name);
        let mut raw = std::ptr::null_mut();
        // SAFETY: Windows returns a single allocation containing the username
        // and a blob with the documented byte length. Data is copied before freeing.
        unsafe {
            if CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut raw) == 0 {
                return if GetLastError() == ERROR_NOT_FOUND {
                    Ok(None)
                } else {
                    Err(UNAVAILABLE)
                };
            }
            let entry = &*raw;
            let name = if entry.UserName.is_null() {
                Ok(String::new())
            } else {
                windows_core::PCWSTR(entry.UserName)
                    .to_string()
                    .map_err(|_| UNAVAILABLE)
            };
            let blob = if entry.CredentialBlob.is_null() {
                Vec::new()
            } else {
                std::slice::from_raw_parts(entry.CredentialBlob, entry.CredentialBlobSize as usize)
                    .to_vec()
            };
            CredFree(raw.cast());
            name.map(|name| Some((name, blob)))
        }
    }

    pub fn write(name: &str, username: &str, mut blob: Vec<u8>) -> Result<(), &'static str> {
        if blob.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
            return Err(UNAVAILABLE);
        }
        let mut name = wide(name);
        let mut username = wide(username);
        let data = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: name.as_mut_ptr(),
            UserName: username.as_mut_ptr(),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        // SAFETY: All pointers refer to owned buffers that live through the synchronous call.
        if unsafe { CredWriteW(&data, 0) } == 0 {
            return Err(UNAVAILABLE);
        }
        Ok(())
    }

    pub fn delete(name: &str) -> Result<(), &'static str> {
        let name = wide(name);
        // SAFETY: The target is a terminated UTF-16 buffer for an app-owned generic entry.
        if unsafe {
            CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) == 0
                && GetLastError() != ERROR_NOT_FOUND
        } {
            return Err(UNAVAILABLE);
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod platform {
    use super::UNAVAILABLE;

    pub fn read(_: &str) -> Result<Option<(String, Vec<u8>)>, &'static str> {
        Ok(None)
    }
    pub fn write(_: &str, _: &str, _: Vec<u8>) -> Result<(), &'static str> {
        Err(UNAVAILABLE)
    }
    pub fn delete(_: &str) -> Result<(), &'static str> {
        Err(UNAVAILABLE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registration_accepts_windows_credentials_and_rejects_malformed_entries() {
        let encoded = "example-secret"
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        let registration = decode_registration("example-client".into(), &encoded).unwrap();
        assert_eq!(registration.0, "example-client");
        assert_eq!(registration.1, "example-secret");
        assert!(decode_registration("example-client".into(), &[0u8]).is_err());
        assert!(decode_registration("example client".into(), &encoded).is_err());
    }
}
