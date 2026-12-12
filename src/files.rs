//! Lectura, escritura atómica, copias de seguridad y recuperación.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub fn hash_str(s: &str) -> u64 {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

pub fn read_text(path: &Path) -> io::Result<String> {
    let bytes = fs::read(path)?;
    String::from_utf8(bytes)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "el archivo no es UTF-8 válido"))
}

/// Escribe `text` en un temporal contiguo y lo renombra sobre `path`:
/// nunca deja el archivo a medias. Respeta enlaces simbólicos y permisos.
pub fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    write_atomic_bytes(path, text.as_bytes())
}

pub fn write_atomic_bytes(path: &Path, data: &[u8]) -> io::Result<()> {
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let dir = target.parent().unwrap_or(Path::new("."));
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "documento".into());
    let tmp = dir.join(format!(".{name}.folio-tmp"));
    let result = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        if let Ok(meta) = fs::metadata(&target) {
            let _ = fs::set_permissions(&tmp, meta.permissions());
        }
        fs::rename(&tmp, &target)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Directorio de estado de Folio (copias y sesión).
pub fn state_dir() -> PathBuf {
    directories::ProjectDirs::from("", "", "folio")
        .map(|d| {
            d.state_dir()
                .unwrap_or_else(|| d.data_local_dir())
                .to_path_buf()
        })
        .unwrap_or_else(|| std::env::temp_dir().join("folio-state"))
}

pub fn config_dir() -> PathBuf {
    directories::ProjectDirs::from("", "", "folio")
        .map(|d| d.config_dir().to_path_buf())
        .unwrap_or_else(|| std::env::temp_dir().join("folio-config"))
}

/// Copia de la versión abierta antes de la primera escritura de la sesión.
pub fn backup_original(dir: &Path, path: &Path, original: &str) {
    let d = dir.join("backup");
    if fs::create_dir_all(&d).is_ok() {
        let key = hash_str(&path.to_string_lossy());
        let _ = fs::write(d.join(format!("{key:016x}.bak")), original);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Recovered {
    pub key: String,
    pub path: Option<PathBuf>,
    pub text: String,
}

fn recovery_dir(dir: &Path) -> PathBuf {
    dir.join("recovery")
}

pub fn save_recovery(dir: &Path, key: &str, path: Option<&Path>, text: &str) {
    let d = recovery_dir(dir);
    if fs::create_dir_all(&d).is_err() {
        return;
    }
    let _ = write_atomic(&d.join(format!("{key}.md")), text);
    let meta = d.join(format!("{key}.path"));
    match path {
        Some(p) => {
            let _ = fs::write(meta, p.to_string_lossy().as_bytes());
        }
        None => {
            let _ = fs::remove_file(meta);
        }
    }
}

pub fn clear_recovery(dir: &Path, key: &str) {
    let d = recovery_dir(dir);
    let _ = fs::remove_file(d.join(format!("{key}.md")));
    let _ = fs::remove_file(d.join(format!("{key}.path")));
}

pub fn list_recovery(dir: &Path) -> Vec<Recovered> {
    let Ok(rd) = fs::read_dir(recovery_dir(dir)) else {
        return Vec::new();
    };
    let mut out: Vec<Recovered> = rd
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension()? != "md" {
                return None;
            }
            let key = p.file_stem()?.to_string_lossy().into_owned();
            let text = fs::read_to_string(&p).ok()?;
            let path = fs::read_to_string(p.with_extension("path"))
                .ok()
                .map(PathBuf::from);
            Some(Recovered { key, path, text })
        })
        .collect();
    out.sort_by(|a, b| a.key.cmp(&b.key));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("folio-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn escritura_atomica_reemplaza_y_no_deja_temporales() {
        let d = tmp("atomic");
        let f = d.join("a.md");
        fs::write(&f, "viejo").unwrap();
        write_atomic(&f, "nuevo\n").unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), "nuevo\n");
        let extra: Vec<_> = fs::read_dir(&d).unwrap().flatten().collect();
        assert_eq!(extra.len(), 1);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn escritura_crea_archivo_nuevo_y_conserva_permisos() {
        use std::os::unix::fs::PermissionsExt;
        let d = tmp("perm");
        let f = d.join("b.md");
        write_atomic(&f, "x").unwrap();
        fs::set_permissions(&f, fs::Permissions::from_mode(0o640)).unwrap();
        write_atomic(&f, "y").unwrap();
        let mode = fs::metadata(&f).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o640);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn escritura_sigue_enlaces_simbolicos() {
        let d = tmp("link");
        let real = d.join("real.md");
        let link = d.join("enlace.md");
        fs::write(&real, "a").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        write_atomic(&link, "b").unwrap();
        assert!(fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read_to_string(&real).unwrap(), "b");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn utf8_invalido_da_error() {
        let d = tmp("utf8");
        let f = d.join("c.md");
        fs::write(&f, [0xff, 0xfe, 0x00]).unwrap();
        assert!(read_text(&f).is_err());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn recuperacion_ida_y_vuelta() {
        let d = tmp("recov");
        save_recovery(&d, "k1", Some(Path::new("/x/y.md")), "texto 1");
        save_recovery(&d, "k2", None, "texto 2");
        let l = list_recovery(&d);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].path.as_deref(), Some(Path::new("/x/y.md")));
        assert_eq!(l[1].path, None);
        clear_recovery(&d, "k1");
        assert_eq!(list_recovery(&d).len(), 1);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn copia_de_seguridad() {
        let d = tmp("bak");
        backup_original(&d, Path::new("/z.md"), "orig");
        let n = fs::read_dir(d.join("backup")).unwrap().count();
        assert_eq!(n, 1);
        fs::remove_dir_all(&d).unwrap();
    }
}
