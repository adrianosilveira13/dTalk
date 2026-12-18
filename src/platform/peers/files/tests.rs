use super::*;
use peer_rooms::{
    Channel,
    model::{Kind as ChannelType, Profile},
};

struct Sandbox(PathBuf);
impl Sandbox {
    fn new() -> Result<Self> {
        let path = std::env::temp_dir().join(format!("files-{}", moxim::core::random_id()));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
    fn vault(&self) -> LocalVault {
        LocalVault(self.0.clone())
    }
    fn photo(&self, name: &str, value: u8) -> Result<PathBuf> {
        let path = self.0.join(name);
        image::RgbImage::from_pixel(240, 300, image::Rgb([value, 140, 200])).save(&path)?;
        Ok(path)
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn server(vault: &mut LocalVault, name: &str) -> Result<PublicKey> {
    let device = Device::create(
        name.into(),
        0,
        peer_rooms::Policy::Isolated,
        vec![Channel::new("Lobby", ChannelType::Text, 0)],
        Profile {
            name: "Test".into(),
            avatar: 0,
        },
    )?;
    vault.store(device.summary(), &device.snapshot()?)?;
    Ok(device.public_key())
}

#[test]
fn global_override_replacement_cleanup_and_fallback() -> Result<()> {
    use PhotoChange::*;
    let temp = Sandbox::new()?;
    let mut vault = temp.vault();
    let a = server(&mut vault, "A")?;
    let b = server(&mut vault, "B")?;
    let original = temp.photo("Imagem com acento á.png", 24)?;
    let other = temp.photo("new.jpg", 213)?;
    assert!(vault.photo(None, Load)?.image.is_none());
    let home = vault.photo(None, Choose(original.clone()))?.image.unwrap();
    fs::remove_file(original)?;
    assert_eq!(vault.photo(Some(a), Load)?.image.unwrap(), home);
    let one = vault.files(Change::Inspect)?;
    assert!(one.cached > 0 && one.total > one.cached);
    assert_eq!(vault.photo(Some(b), Load)?.image.unwrap(), home);
    let repeated = vault.files(Change::Inspect)?;
    assert_eq!(one.total, repeated.total);
    assert_eq!(repeated.servers.len(), 3);
    assert_eq!(repeated.servers[1].images, repeated.servers[2].images);
    assert_eq!(repeated.servers[1].images, repeated.cached);
    assert!(vault.photo(Some(a), Remove)?.image.is_none());
    assert_eq!(vault.photo(Some(b), Load)?.image.unwrap(), home);
    let new = vault.photo(Some(a), Choose(other.clone()))?.image.unwrap();
    assert_ne!(new, home);
    fs::write(&other, b"invalid jpeg")?;
    assert!(vault.photo(Some(a), Choose(other)).is_err());
    assert_eq!(vault.photo(Some(a), Load)?.image.unwrap(), new);
    assert_eq!(vault.photo(Some(a), Restore)?.image.unwrap(), home);
    let report = vault.files(Change::Clear)?;
    assert_eq!(report.cached, 0);
    assert_eq!(report.total, one.total - one.cached);
    assert_eq!(vault.photo(Some(a), Load)?.image.unwrap(), home);
    let store = Store::load(&vault)?;
    let saved = store.selected(HOME).unwrap();
    fs::write(store.object(&saved), b"invalid")?;
    vault.files(Change::Clear)?;
    let missing = vault.photo(Some(a), Load)?;
    assert!(missing.image.is_none() && missing.unavailable);
    assert!(vault.photo(None, Remove)?.image.is_none());
    assert_eq!(vault.files(Change::Inspect)?.total, 0);
    Ok(())
}

#[test]
fn shared_objects_need_a_local_reference_and_age_per_server() -> Result<()> {
    let temp = Sandbox::new()?;
    let mut vault = temp.vault();
    let server_a = server(&mut vault, "A")?;
    let server_b = server(&mut vault, "B")?;
    let a = scope(Some(server_a));
    let b = scope(Some(server_b));
    let mut store = Store::load(&vault)?;
    let image = store.cache(&a, b"shared", Kind::Image, None)?;
    assert!(store.cached(&b, &image).is_none());
    assert_eq!(image, store.cache(&b, b"shared", Kind::Image, None)?);
    let sound = store.cache(&a, b"short sound", Kind::Sound, None)?;
    let other = store.cache(&b, b"misc", Kind::Other, None)?;
    store.commit()?;
    let info = vault.files(Change::Inspect)?;
    assert_eq!(info.cached, store.sizes.values().sum::<u64>());
    assert_eq!(info.servers[1].images, store.sizes[&image]);
    assert_eq!(info.servers[1].sounds, store.sizes[&sound]);
    assert_eq!(info.servers[2].other, store.sizes[&other]);
    let mut store = Store::load(&vault)?;
    assert_eq!(store.cached(&b, &image).unwrap(), b"shared");
    assert_ne!(fs::read(store.object(&image))?, b"shared");
    let time = now();
    store
        .indexes
        .get_mut(&a)
        .unwrap()
        .cache
        .get_mut(&image)
        .unwrap()
        .last_used = time - 86_400;
    store
        .indexes
        .get_mut(&a)
        .unwrap()
        .cache
        .get_mut(&sound)
        .unwrap()
        .last_used = time - 100;
    store.policy.days = 1;
    store.trim(time, store.sizes[&image] + store.sizes[&other]);
    store.commit()?;
    assert!(store.cached(&a, &image).is_none());
    assert!(store.cached(&a, &sound).is_none());
    assert_eq!(store.cached(&b, &image).unwrap(), b"shared");
    assert!(!store.object(&sound).exists());
    assert!(store.object(&other).exists());
    let configured = Policy { mib: 16, days: 3 };
    vault.files(Change::Configure(configured))?;
    assert_eq!(temp.vault().files(Change::Inspect)?.policy, configured);
    assert!(
        vault
            .files(Change::Configure(Policy { mib: 1, days: 0 }))
            .is_err()
    );
    vault.forget(server_a)?;
    assert!(store.object(&image).exists());
    vault.forget(server_b)?;
    assert_eq!(vault.files(Change::Inspect)?.total, 0);
    Ok(())
}

#[test]
fn misplaced_indexes_and_foreign_files_are_safe() -> Result<()> {
    let temp = Sandbox::new()?;
    let mut vault = temp.vault();
    let a = server(&mut vault, "A")?;
    let b = server(&mut vault, "B")?;
    let picture = temp.photo("orig.png", 177)?;
    vault.photo(Some(a), PhotoChange::Choose(picture.clone()))?;
    vault.photo(Some(b), PhotoChange::Remove)?;
    let dir = vault.servers()?.join(BASE);
    let first = dir.join(scope(Some(a))).join(INDEX_FILE);
    let second = dir.join(scope(Some(b))).join(INDEX_FILE);
    let backup = fs::read(&second)?;
    fs::copy(&first, &second)?;
    assert!(vault.photo(Some(b), PhotoChange::Load).is_err());
    assert!(vault.files(Change::Clear).is_err());
    fs::write(&second, backup)?;
    let untouched = dir.join(OBJECTS).join("holiday.png");
    fs::write(&untouched, b"user")?;
    let lookalike = dir.join(OBJECTS).join(format!("{}.mgb", "a".repeat(64)));
    fs::write(&lookalike, b"unrelated")?;
    vault.files(Change::Clear)?;
    assert_eq!(fs::read(&untouched)?, b"user");
    assert_eq!(fs::read(&lookalike)?, b"unrelated");
    assert!(picture.exists());
    assert!(vault.photo(Some(a), PhotoChange::Load)?.image.is_some());
    assert!(vault.photo(Some(b), PhotoChange::Load)?.image.is_none());
    Ok(())
}
