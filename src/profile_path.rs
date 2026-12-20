//! One location for the desktop and its standalone guide. Reuse a recognized
//! pre-rename profile in place so an upgrade never moves or duplicates identities.
use std::path::{Path, PathBuf};

fn has_profile(dir: &Path) -> bool {
    dir.join("perfil.json").is_file()
        || dir.join("perfil.mgp").is_file()
        || dir.join("Servidores").is_dir()
        || dir.join("PastaServidores.fpl").is_file()
        || dir.join("Redes").is_dir()
        || dir.join("Metricas").is_dir()
        || dir.join("Updates/automatic.json").is_file()
}

pub fn location(local: &Path) -> PathBuf {
    let current = local.join("Manga");
    ["Manga", "Moxim", "Fluxo"]
        .into_iter()
        .map(|name| local.join(name))
        .find(|dir| has_profile(dir))
        .unwrap_or(current)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn old_profiles_stay_in_place_and_a_distinct_new_profile_takes_priority() {
        let root = std::env::temp_dir().join(format!("moxim-profile-{}", crate::core::random_id()));
        let old = root.join("Fluxo");
        let new = root.join("Moxim");
        assert_eq!(location(&root), root.join("Manga"));
        fs::create_dir_all(old.join("Pacotes")).unwrap();
        assert_eq!(location(&root), root.join("Manga"));
        fs::create_dir_all(old.join("Servidores")).unwrap();
        fs::write(old.join("Servidores/test.fp2"), b"sentinel").unwrap();
        assert_eq!(location(&root), old);
        assert!(!new.exists());
        fs::create_dir_all(&new).unwrap();
        fs::write(new.join("perfil.mgp"), b"sealed settings").unwrap();
        assert_eq!(location(&root), new);
        fs::remove_file(new.join("perfil.mgp")).unwrap();
        fs::create_dir_all(new.join("Pacotes")).unwrap();
        assert_eq!(location(&root), old);
        fs::write(new.join("perfil.json"), b"{}").unwrap();
        assert_eq!(location(&root), new);
        assert_eq!(
            fs::read(old.join("Servidores/test.fp2")).unwrap(),
            b"sentinel"
        );
        fs::remove_dir_all(root).unwrap();
    }
}
