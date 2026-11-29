//! Host passwords live in the OS credential store (macOS Keychain, Windows
//! Credential Manager), never in Orbit's config files.

const SERVICE: &str = "dev.loserlabs.Orbit";

fn entry(host_id: &str) -> keyring::Result<keyring::Entry> {
    keyring::Entry::new(SERVICE, &format!("host:{host_id}"))
}

pub fn get(host_id: &str) -> Option<String> {
    entry(host_id).ok()?.get_password().ok()
}

pub fn set(host_id: &str, password: &str) -> Result<(), String> {
    entry(host_id)
        .and_then(|e| e.set_password(password))
        .map_err(|e| e.to_string())
}

pub fn update(
    host_id: &str,
    password: Option<&str>,
    save_host: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let entry = entry(host_id).map_err(|e| format!("Couldn't access the saved password: {e}"))?;
    update_entry(&entry, password, save_host)
}

fn update_entry(
    entry: &keyring::Entry,
    password: Option<&str>,
    save_host: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let previous = match entry.get_password() {
        Ok(password) => Some(password),
        Err(keyring::Error::NoEntry) => None,
        Err(e) => return Err(format!("Couldn't read the saved password: {e}")),
    };
    if previous.as_deref() == password {
        return save_host();
    }
    write_password(entry, password).map_err(|e| format!("Couldn't update the password: {e}"))?;
    if let Err(error) = save_host() {
        if let Err(e) = write_password(entry, previous.as_deref()) {
            return Err(format!(
                "{error}. Couldn't restore the previous password: {e}"
            ));
        }
        return Err(error);
    }
    Ok(())
}

fn write_password(entry: &keyring::Entry, password: Option<&str>) -> keyring::Result<()> {
    if let Some(password) = password {
        entry.set_password(password)
    } else {
        match entry.delete_credential() {
            Err(keyring::Error::NoEntry) => Ok(()),
            result => result,
        }
    }
}

pub fn forget(host_id: &str) {
    if let Ok(e) = entry(host_id) {
        let _ = e.delete_credential();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_host_save_restores_the_previous_credential() {
        let entry =
            keyring::Entry::new_with_credential(Box::new(keyring::mock::MockCredential::default()));
        let fail = || Err("file write failed".into());
        assert!(update_entry(&entry, Some("new"), fail).is_err());
        assert!(matches!(entry.get_password(), Err(keyring::Error::NoEntry)));

        entry.set_password("original").unwrap();
        for password in [Some("replacement"), None] {
            assert!(update_entry(&entry, password, fail).is_err());
            assert_eq!(entry.get_password().unwrap(), "original");
        }
    }
}
