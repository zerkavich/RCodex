//! Remember only the last saved thread ID. No messages, titles, URLs,
//! permissions or filenames participate in startup selection.
use crate::{recovery::transform, transport::DATA};
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};

pub fn valid(id: &str) -> bool {
    uuid::Uuid::try_parse(id).is_ok() && id.len() == 36
}

pub struct Location {
    file: PathBuf,
    scope: [u8; 32],
}
impl Location {
    pub fn current(identity: &str) -> Self {
        Self::at(&Path::new(DATA).join("startup"), identity)
    }
    fn at(root: &Path, identity: &str) -> Self {
        let hash = Sha256::digest(format!("CodexRust/launch/1/{identity}"));
        Self {
            file: root.join(format!("{hash:x}.dat")),
            scope: hash.into(),
        }
    }
    pub fn read(&self) -> Result<Option<String>> {
        let m = match fs::symlink_metadata(&self.file) {
            Ok(m) => m,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        ensure!(m.is_file() && m.len() <= 8192, "Unexpected startup file.");
        let id = String::from_utf8(transform(&fs::read(&self.file)?, &self.scope, false)?)?;
        ensure!(valid(&id), "Invalid saved conversation.");
        Ok(Some(id))
    }
    pub fn write(&self, id: Option<&str>) -> Result<()> {
        let Some(id) = id else {
            match fs::remove_file(&self.file) {
                Ok(()) => (),
                Err(e) if e.kind() == ErrorKind::NotFound => (),
                Err(e) => return Err(e.into()),
            }
            return Ok(());
        };
        ensure!(valid(id), "Invalid conversation ID.");
        let bytes = transform(id.as_bytes(), &self.scope, true)?;
        fs::create_dir_all(self.file.parent().unwrap())?;
        let temp = self
            .file
            .with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        let mut file = fs::File::create_new(&temp)?;
        let finish = (move || {
            file.write_all(&bytes)?;
            file.sync_all()
        })();
        if let Err(e) = finish.and_then(|_| fs::rename(&temp, &self.file)) {
            let _ = fs::remove_file(&temp);
            return Err(e.into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn startup_restores_an_encrypted_id_for_its_own_account_only() {
        let dir = std::env::temp_dir().join(format!("startup-{}", uuid::Uuid::new_v4()));
        let a = Location::at(&dir, "user one");
        let b = Location::at(&dir, "user two");
        let id = uuid::Uuid::new_v4().to_string();
        assert!(a.read().unwrap().is_none() && b.read().unwrap().is_none());
        assert!(a.write(Some("@draft")).is_err());
        a.write(Some(&id)).unwrap();
        assert_eq!(a.read().unwrap().as_deref(), Some(id.as_str()));
        assert!(b.read().unwrap().is_none());
        assert!(
            !fs::read(&a.file)
                .unwrap()
                .windows(id.len())
                .any(|s| s == id.as_bytes())
        );
        fs::copy(&a.file, &b.file).unwrap();
        assert!(b.read().is_err());
        b.write(None).unwrap();
        let id = uuid::Uuid::new_v4().to_string();
        a.write(Some(&id)).unwrap();
        assert_eq!(a.read().unwrap(), Some(id));
        a.write(None).unwrap();
        assert!(a.read().unwrap().is_none());
        fs::remove_dir(dir).unwrap()
    }
}
