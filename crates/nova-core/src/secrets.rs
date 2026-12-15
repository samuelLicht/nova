//! Secretos guardados fuera de la base de datos y de la configuración.
//!
//! En Windows van al Administrador de credenciales, cifrados con la cuenta de
//! Windows del usuario. Nunca se escriben en `config.toml`, en la base de
//! datos ni en los registros.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::error::{NovaError, Result};

/// Prefijo de todo lo que guarda NOVA en el Administrador de credenciales.
pub const TARGET_PREFIX: &str = "NOVA/";

pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> Result<Option<String>>;
    fn set(&self, key: &str, value: &str) -> Result<()>;
    fn delete(&self, key: &str) -> Result<()>;
}

/// Para pruebas: vive solo en memoria.
#[derive(Default)]
pub struct MemoryStore {
    values: Mutex<HashMap<String, String>>,
}

impl SecretStore for MemoryStore {
    fn get(&self, key: &str) -> Result<Option<String>> {
        Ok(self.values.lock().unwrap().get(key).cloned())
    }

    fn set(&self, key: &str, value: &str) -> Result<()> {
        self.values
            .lock()
            .unwrap()
            .insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<()> {
        self.values.lock().unwrap().remove(key);
        Ok(())
    }
}

/// El almacén del sistema: el Administrador de credenciales de Windows.
pub fn system_store() -> Box<dyn SecretStore> {
    #[cfg(windows)]
    {
        Box::new(windows_store::CredentialManager)
    }
    #[cfg(not(windows))]
    {
        Box::new(Unsupported)
    }
}

#[cfg(not(windows))]
struct Unsupported;

#[cfg(not(windows))]
impl SecretStore for Unsupported {
    fn get(&self, _key: &str) -> Result<Option<String>> {
        Ok(None)
    }

    fn set(&self, _key: &str, _value: &str) -> Result<()> {
        Err(NovaError::System(
            "guardar credenciales solo funciona en Windows".into(),
        ))
    }

    fn delete(&self, _key: &str) -> Result<()> {
        Ok(())
    }
}

#[cfg(windows)]
mod windows_store {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_NOT_FOUND;
    use windows::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_FLAGS,
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
    };

    use super::*;

    pub struct CredentialManager;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn target(key: &str) -> Vec<u16> {
        wide(&format!("{TARGET_PREFIX}{key}"))
    }

    fn not_found(e: &windows::core::Error) -> bool {
        e.code() == ERROR_NOT_FOUND.to_hresult()
    }

    impl SecretStore for CredentialManager {
        fn get(&self, key: &str) -> Result<Option<String>> {
            let name = target(key);
            let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
            // SAFETY: nombre terminado en cero; CredReadW llena `cred` y se
            // libera con CredFree después de copiar el contenido.
            unsafe {
                match CredReadW(PCWSTR(name.as_ptr()), CRED_TYPE_GENERIC, None, &mut cred) {
                    Ok(()) => {}
                    Err(e) if not_found(&e) => return Ok(None),
                    Err(e) => {
                        return Err(NovaError::System(format!(
                            "no pude leer la credencial: {e}"
                        )))
                    }
                }
                let c = &*cred;
                let bytes =
                    std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize);
                let value = String::from_utf8(bytes.to_vec()).ok();
                CredFree(cred as *const _);
                Ok(value)
            }
        }

        fn set(&self, key: &str, value: &str) -> Result<()> {
            let mut name = target(key);
            let mut user = wide("NOVA");
            let mut blob = value.as_bytes().to_vec();
            let cred = CREDENTIALW {
                Flags: CRED_FLAGS(0),
                Type: CRED_TYPE_GENERIC,
                TargetName: windows::core::PWSTR(name.as_mut_ptr()),
                CredentialBlobSize: blob.len() as u32,
                CredentialBlob: blob.as_mut_ptr(),
                Persist: CRED_PERSIST_LOCAL_MACHINE,
                UserName: windows::core::PWSTR(user.as_mut_ptr()),
                ..Default::default()
            };
            // SAFETY: todos los punteros apuntan a búferes vivos durante la llamada.
            unsafe { CredWriteW(&cred, 0) }
                .map_err(|e| NovaError::System(format!("no pude guardar la credencial: {e}")))
        }

        fn delete(&self, key: &str) -> Result<()> {
            let name = target(key);
            // SAFETY: nombre terminado en cero.
            match unsafe { CredDeleteW(PCWSTR(name.as_ptr()), CRED_TYPE_GENERIC, None) } {
                Ok(()) => Ok(()),
                Err(e) if not_found(&e) => Ok(()),
                Err(e) => Err(NovaError::System(format!(
                    "no pude borrar la credencial: {e}"
                ))),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_round_trip() {
        let store = MemoryStore::default();
        assert_eq!(store.get("x").unwrap(), None);
        store.set("x", "secreto").unwrap();
        assert_eq!(store.get("x").unwrap().as_deref(), Some("secreto"));
        store.delete("x").unwrap();
        assert_eq!(store.get("x").unwrap(), None);
    }
}
