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
    let home = vault
        .photo(None, Choose(original.clone(), true))?
        .image
        .unwrap();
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
    let new = vault
        .photo(Some(a), Choose(other.clone(), true))?
        .image
        .unwrap();
    assert_ne!(new, home);
    fs::write(&other, b"invalid jpeg")?;
    assert!(vault.photo(Some(a), Choose(other, true)).is_err());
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
    vault.photo(Some(a), PhotoChange::Choose(picture.clone(), true))?;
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

#[test]
fn legacy_portraits_stay_private_and_each_server_can_opt_in_separately() -> Result<()> {
    use PhotoChange::*;
    let temp = Sandbox::new()?;
    let mut vault = temp.vault();
    let a = server(&mut vault, "A")?;
    let b = server(&mut vault, "B")?;
    let old = temp.photo("old.png", 20)?;
    let home = vault.photo(None, Choose(old, false))?.image;
    // No sharing field in a 1.15 index. Exercise the same protected on-disk format.
    let mut index = Store::load(&vault)?;
    index.indexes.get_mut(HOME).unwrap().shared = None;
    index.commit()?;
    assert!(!vault.photo(None, Load)?.shared);
    assert!(!vault.photo(Some(a), Load)?.shared);
    let opt_in = vault.photo(Some(a), Share(true))?;
    assert!(opt_in.custom && opt_in.shared);
    assert_eq!(opt_in.image, home);
    assert!(!vault.photo(Some(b), Load)?.shared);
    assert!(!vault.photo(None, Load)?.shared);
    let next = vault.photo(None, Choose(temp.photo("next.png", 90)?, true))?;
    assert!(next.shared && next.image != home);
    assert_eq!(vault.photo(Some(a), Load)?.image, home);
    assert_eq!(vault.photo(Some(b), Load)?.image, next.image);
    assert!(vault.photo(Some(b), Load)?.shared);
    let private = vault.photo(Some(a), Share(false))?;
    assert!(!private.shared && private.image == home);
    assert_eq!(vault.photo(Some(a), Restore)?.image, next.image);
    assert!(vault.photo(Some(a), Load)?.shared);
    assert!(!vault.photo(Some(a), Remove)?.shared);
    assert!(vault.photo(Some(a), Load)?.image.is_none());
    assert!(vault.photo(Some(b), Load)?.shared);
    Ok(())
}

#[test]
fn thumbnail_cache_requires_its_own_server_reference_and_survives_corrupt_bytes() -> Result<()> {
    use peer_rooms::PhotoCache;
    let temp = Sandbox::new()?;
    let mut vault = temp.vault();
    let a = server(&mut vault, "A")?;
    let b = server(&mut vault, "B")?;
    let image = vault
        .photo(None, PhotoChange::Choose(temp.photo("img.png", 77)?, false))?
        .image
        .unwrap();
    let hash = image.sha256();
    assert!(PhotoCache::load(&mut vault, a, hash)?.is_none());
    PhotoCache::store(&mut vault, a, &image)?;
    assert!(PhotoCache::load(&mut vault, b, hash)?.is_none());
    assert_eq!(
        PhotoCache::load(&mut vault, a, hash)?.as_ref(),
        Some(&image)
    );
    assert!(PhotoCache::load(&mut vault, a, [0; 32])?.is_none());
    let store = Store::load(&vault)?;
    let key = store.indexes[&scope(Some(a))].cache.keys().next().unwrap();
    let path = store.object(key);
    assert_ne!(fs::read(&path)?, image.png());
    fs::write(path, b"bad cache")?;
    assert!(PhotoCache::load(&mut vault, a, hash)?.is_none());
    PhotoCache::store(&mut vault, a, &image)?;
    PhotoCache::store(&mut vault, b, &image)?;
    vault.forget(a)?;
    assert!(PhotoCache::load(&mut vault, a, hash)?.is_none());
    assert!(PhotoCache::store(&mut vault, a, &image).is_err());
    assert_eq!(
        PhotoCache::load(&mut vault, b, hash)?.as_ref(),
        Some(&image)
    );
    vault.files(Change::Clear)?;
    assert!(PhotoCache::load(&mut vault, b, hash)?.is_none());
    assert_eq!(vault.photo(None, PhotoChange::Load)?.image, Some(image));
    Ok(())
}

#[test]
fn offline_author_photo_reopens_and_shares_only_when_allowed_then_clear_keeps_membership()
-> Result<()> {
    use peer_rooms::{Command, Ephemeral, Invitation, Node, Notice, PhotoCache};
    use std::time::{Duration, Instant};
    fn until(step: &str, mut ready: impl FnMut() -> bool) -> Result<()> {
        let end = Instant::now() + Duration::from_secs(10);
        while !ready() {
            ensure!(Instant::now() < end, "Loopback photo timed out at {step}");
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    }
    let source = Sandbox::new()?;
    let image = source
        .vault()
        .photo(
            None,
            PhotoChange::Choose(source.photo("guest.png", 166)?, true),
        )?
        .image
        .unwrap();
    let profile = |name: &str| Profile {
        name: name.into(),
        avatar: 0,
    };
    let owner = Device::create(
        "Local".into(),
        0,
        peer_rooms::Policy::Isolated,
        vec![Channel::new("Lobby", ChannelType::Text, 0)],
        profile("Host"),
    )?;
    let server = owner.summary().server;
    let host = owner.start(Ephemeral)?;
    until("owner startup", || host.control.view().ready)?;
    host.control.request(Command::Invite {
        scope: 0,
        single: false,
        lifetime_secs: 120,
    })?;
    let Notice::Invitation(text) = host.control.notices.recv_timeout(Duration::from_secs(5))?
    else {
        anyhow::bail!("Loopback invite failed");
    };
    let dest = Sandbox::new()?;
    let mut vault = dest.vault();
    let sees = |n: &Node| {
        n.control
            .view()
            .roster
            .iter()
            .any(|m| m.profile.name == "Host" && m.photo.as_ref() == Some(&image))
    };
    let guest =
        Device::join(Invitation::parse(&text)?, profile("Guest"))?.start(vault.clone().session(
            None,
            FilePreferences {
                download_photos: false,
                share_cached_photos: false,
                ..Default::default()
            },
        ))?;
    let third = Sandbox::new()?;
    let mut reader = third.vault();
    let peer = Device::join(Invitation::parse(&text)?, profile("Reader"))?.start(
        reader.clone().session(
            None,
            FilePreferences {
                share_cached_photos: false,
                ..Default::default()
            },
        ),
    )?;
    until("three participants", || {
        guest.control.view().online == 3 && peer.control.view().online == 3
    })?;
    peer.control.shutdown();
    until("reader left", || guest.control.view().online == 2)?;
    host.control
        .request(Command::SetPhoto(Some(image.clone())))?;
    assert!(!guest.control.view().download_photos);
    assert!(!guest.control.view().share_cached_photos);
    std::thread::sleep(Duration::from_millis(950));
    assert!(!sees(&guest) && vault.files(Change::Inspect)?.cached == 0);
    guest.control.request(Command::DownloadPhotos(true))?;
    until("direct download", || sees(&guest))?;
    guest.control.shutdown();
    host.control.shutdown();
    assert_eq!(
        PhotoCache::load(&mut vault, server, image.sha256())?.as_ref(),
        Some(&image)
    );
    let offline = vault
        .load(server, &Default::default())?
        .start(vault.clone().session(
            None,
            FilePreferences {
                download_photos: false,
                share_cached_photos: false,
                ..Default::default()
            },
        ))?;
    until("disk restore", || {
        offline.control.view().ready && sees(&offline)
    })?;
    assert_eq!(offline.control.view().online, 1);
    // The only reachable source is the guest's restored Windows cache.
    // Its stored opt-out must apply before the first handshake.
    let peer = reader
        .load(server, &Default::default())?
        .start(reader.clone().session(
            None,
            FilePreferences {
                share_cached_photos: false,
                ..Default::default()
            },
        ))?;
    until("reader reconnected", || peer.control.view().online == 2)?;
    std::thread::sleep(Duration::from_millis(950));
    assert!(!sees(&peer) && reader.files(Change::Inspect)?.cached == 0);
    offline.control.request(Command::ShareCachedPhotos(true))?;
    until("cached download", || sees(&peer))?;
    assert!(!offline.control.view().download_photos);
    peer.control.shutdown();
    assert_eq!(
        PhotoCache::load(&mut reader, server, image.sha256())?.as_ref(),
        Some(&image)
    );
    offline.control.shutdown();
    assert_eq!(vault.files(Change::Clear)?.cached, 0);
    let clean = vault
        .load(server, &Default::default())?
        .start(vault.clone().session(None, FilePreferences::default()))?;
    until("cache cleared", || {
        clean.control.view().ready && clean.control.view().roster.len() == 3
    })?;
    assert!(!sees(&clean));
    clean.control.shutdown();
    Ok(())
}

#[test]
fn sound_originals_survive_eviction_and_authority_never_follows_a_digest() -> Result<()> {
    use peer_rooms::soundboard::{Clip, Store as Sounds};
    let temp = Sandbox::new()?;
    let mut vault = temp.vault();
    let a = server(&mut vault, "A")?;
    let b = server(&mut vault, "B")?;
    let clip = Clip::encode(&[[1200, -2000]; 1000])?;
    let h = clip.sha256();
    Sounds::store(&mut vault, a, &clip, true)?;
    assert_eq!(Sounds::inventory(&mut vault, a)?, Some(vec![h]));
    assert_eq!(Sounds::inventory(&mut vault, b)?, Some(vec![]));
    let report = vault.files(Change::Inspect)?;
    assert!(report.total > 0 && report.cached == 0);
    assert_eq!(
        report
            .servers
            .iter()
            .find(|u| u.name == "A")
            .unwrap()
            .sounds,
        report.total
    );
    assert!(Sounds::load(&mut vault, b, h)?.is_none());
    Sounds::store(&mut vault, b, &clip, false)?;
    assert_eq!(
        Sounds::load(&mut vault, b, h)?.unwrap().bytes(),
        clip.bytes()
    );
    let store = Store::load(&vault)?;
    assert_eq!(store.sizes.len(), 1);
    let bytes = fs::read(store.object(store.sizes.keys().next().unwrap()))?;
    assert!(!bytes.windows(clip.bytes().len()).any(|b| b == clip.bytes()));
    assert_eq!(Sounds::inventory(&mut vault, b)?, Some(vec![h]));
    let generation = sound_generation();
    let cleaned = vault.files(Change::Clear)?;
    assert_ne!(sound_generation(), generation);
    assert_eq!(Sounds::inventory(&mut vault, b)?, Some(vec![]));
    assert_eq!(cleaned.total, report.total);
    assert!(Sounds::load(&mut vault, b, h)?.is_none());
    assert!(Sounds::load(&mut vault, a, h)?.is_some());
    Sounds::store(&mut vault, b, &clip, false)?;
    Sounds::retain(&mut vault, a, &[h, h], &[h, h])?;
    assert!(Sounds::load(&mut vault, a, h)?.is_some());
    Sounds::retain(&mut vault, a, &[], &[])?;
    assert!(Sounds::load(&mut vault, a, h)?.is_none());
    assert_eq!(vault.files(Change::Inspect)?.cached, report.total);
    Sounds::retain(&mut vault, b, &[], &[])?;
    assert_eq!(vault.files(Change::Inspect)?.total, 0);
    Ok(())
}

#[test]
fn wallpaper_is_scoped_pinned_and_never_uses_the_source_path_again() -> Result<()> {
    use wall::{Import, Scene, Wallpaper};
    let temp = Sandbox::new()?;
    let mut vault = temp.vault();
    let a = server(&mut vault, "A")?;
    let b = server(&mut vault, "B")?;
    let path = temp.photo("Viagem privada.jpg", 201)?;
    let (item, _) = Import::open(&path)?;
    let scene = item.scene.clone();
    let slides = Wallpaper {
        scenes: vec![Scene::Aurora, scene.clone(), Scene::Farol],
        seconds: 30,
        shade: 35,
    };
    let image = Wallpaper {
        scenes: vec![scene.clone()],
        ..Default::default()
    };
    let reset = Wallpaper::default();
    vault.save_wallpaper(a, 3, &slides, std::slice::from_ref(&item))?;
    fs::remove_file(&path)?;
    let report = vault.files(Change::Clear)?;
    assert!(report.total > 0);
    assert_eq!(report.cached, 0);
    assert_eq!(vault.wallpaper(a, 3)?, slides);
    assert_eq!(vault.wallpaper(a, 4)?, reset);
    assert_eq!(vault.wallpaper(b, 3)?, reset);
    let store = Store::load(&vault)?;
    let key = slides.keys().next().unwrap();
    let protected = fs::read(store.object(key))?;
    let normalized = store.read_object(key)?;
    assert!(image::load_from_memory(&normalized).is_ok());
    assert!(!protected.windows(normalized.len()).any(|v| v == normalized));
    assert!(!serde_json::to_string(&store.indexes[&scope(Some(a))])?.contains("Viagem"));
    assert_eq!(vault.scene(a, 3, &scene)?.dimensions(), (240, 300));
    for (server, room) in [(a, 4), (b, 3)] {
        assert!(vault.scene(server, room, &scene).is_err());
        assert!(vault.save_wallpaper(server, room, &image, &[]).is_err());
    }
    // The same bytes may be selected independently. Keep just one object
    // until the last reference is reset.
    vault.save_wallpaper(a, 4, &image, &[item])?;
    assert_eq!(vault.files(Change::Inspect)?.total, report.total);
    vault.save_wallpaper(a, 3, &reset, &[])?;
    assert_eq!(vault.wallpaper(a, 3)?, reset);
    assert_eq!(vault.wallpaper(a, 4)?, image);
    assert!(vault.scene(a, 3, &scene).is_err());
    assert!(vault.scene(a, 4, &scene).is_ok());
    vault.save_wallpaper(a, 4, &reset, &[])?;
    assert_eq!(vault.files(Change::Inspect)?.total, 0);
    assert!(!store.object(key).exists());
    Ok(())
}

#[test]
fn wallpaper_gallery_is_private_until_submitted_pinned_and_repaired_per_server() -> Result<()> {
    use peer_rooms::wall::{MAX_APPROVED, MAX_IMAGE, MAX_PENDING, Snapshot};
    use wall::{Import, Wallpaper};
    let temp = Sandbox::new()?;
    let mut vault = temp.vault();
    let a = server(&mut vault, "A")?;
    let b = server(&mut vault, "B")?;
    let path = temp.photo("Férias confidenciais.png", 102)?;
    let (local, _) = Import::open(&path)?;
    let choice = Wallpaper {
        scenes: vec![local.scene.clone()],
        ..Default::default()
    };
    vault.save_wallpaper(a, 3, &choice, &[local])?;
    let mut gallery = vault.gallery_store();
    assert!(gallery.load(a)?.images.is_empty());
    let old = Store::load(&vault)?;
    assert!(old.indexes[&scope(Some(a))].gallery.is_none());
    let key = choice.keys().next().unwrap();
    let only_local = vault.files(Change::Inspect)?.total;

    // Explicit submission of the same normalized file should use one
    // encrypted object with two independently revocable references.
    let submitted = Import::shared(&path)?;
    fs::remove_file(path)?;
    let state = Snapshot {
        journal: b"private queue entry".to_vec(),
        images: vec![submitted.bytes().into()],
    };
    gallery.save(a, &state)?;
    assert_eq!(vault.files(Change::Clear)?.total, only_local);
    assert!(gallery.load(b)?.images.is_empty());
    let reopened = temp.vault().gallery_store().load(a)?;
    assert_eq!(reopened.journal, state.journal);
    assert_eq!(reopened.images, state.images);
    let protected = fs::read(old.object(key))?;
    assert!(
        !protected
            .windows(submitted.bytes().len())
            .any(|v| v == submitted.bytes())
    );
    vault.save_wallpaper(a, 3, &Wallpaper::default(), &[])?;
    assert!(old.object(key).is_file());
    assert!(
        !serde_json::to_string(&Store::load(&vault)?.indexes[&scope(Some(a))])?.contains("Férias")
    );
    for invalid in [
        Snapshot {
            journal: vec![0; 65537],
            ..Default::default()
        },
        Snapshot {
            images: vec![vec![0; MAX_IMAGE + 1].into()],
            ..Default::default()
        },
        Snapshot {
            images: vec![submitted.bytes().into(); MAX_PENDING + MAX_APPROVED + 1],
            ..Default::default()
        },
    ] {
        assert!(gallery.save(a, &invalid).is_err());
    }
    fs::write(old.object(key), b"damaged")?;
    assert!(gallery.load(a)?.images.is_empty());
    gallery.save(a, &state)?;
    assert_eq!(gallery.load(a)?.images, state.images);
    gallery.save(b, &state)?;
    gallery.save(a, &Snapshot::default())?;
    assert!(gallery.load(a)?.images.is_empty());
    assert_eq!(gallery.load(b)?.images, state.images);
    vault.forget(b)?;
    assert!(!old.object(key).exists());
    assert!(gallery.save(b, &state).is_err());
    assert_eq!(vault.files(Change::Inspect)?.total, 0);
    Ok(())
}

#[test]
fn wallpaper_accepts_stills_and_rejects_inconsistent_or_oversized_input() -> Result<()> {
    use wall::{Import, MAX_SLIDES, Scene, Wallpaper};
    let temp = Sandbox::new()?;
    let mut vault = temp.vault();
    let a = server(&mut vault, "A")?;
    let scene = temp.0.join("mountain.webp");
    let png = temp.0.join("water.png");
    image::RgbaImage::from_pixel(2900, 290, image::Rgba([50, 80, 70, 0])).save(&scene)?;
    let (webp, thumb) = Import::open(&scene)?;
    assert_eq!(thumb.dimensions(), (520, 52));
    image::RgbImage::from_pixel(80, 180, image::Rgb([1, 2, 3])).save(&png)?;
    let (png, _) = Import::open(&png)?;
    let choices = Wallpaper {
        scenes: vec![webp.scene.clone(), png.scene.clone()],
        seconds: 300,
        shade: 70,
    };
    vault.save_wallpaper(a, 3, &choices, &[webp, png])?;
    let rendered = vault.scene(a, 3, &choices.scenes[0])?;
    assert_eq!(rendered.dimensions(), (2560, 256));
    assert!(rendered.pixels().all(|px| px[3] == 255));
    assert!(vault.save_wallpaper(a, 0, &choices, &[]).is_err());
    for bad in [
        Wallpaper {
            scenes: vec![],
            ..choices.clone()
        },
        Wallpaper {
            scenes: vec![Scene::Manga, Scene::Manga],
            ..choices.clone()
        },
        Wallpaper {
            scenes: (0..=MAX_SLIDES)
                .map(|i| Scene::Image(format!("{i:064x}")))
                .collect(),
            ..choices.clone()
        },
        Wallpaper {
            scenes: vec![Scene::Image("../not-an-image".into())],
            ..choices.clone()
        },
        Wallpaper {
            seconds: 1,
            ..choices.clone()
        },
        Wallpaper {
            shade: 71,
            ..choices.clone()
        },
    ] {
        assert!(!bad.valid());
        assert!(vault.save_wallpaper(a, 3, &bad, &[]).is_err());
    }
    fs::write(&scene, b"invalid")?;
    assert!(Import::open(&scene).is_err());
    fs::File::create(&scene)?.set_len((16 << 20) + 1)?;
    assert!(Import::open(&scene).is_err());
    assert_eq!(vault.wallpaper(a, 3)?, choices);
    Ok(())
}

#[test]
fn sound_scan_after_relocation_rejects_corrupt_or_expired_copies_without_extending_lifetime()
-> Result<()> {
    use peer_rooms::soundboard::{Clip, Store as Sounds};
    let old = Sandbox::new()?;
    let new = Sandbox::new()?;
    let mut vault = old.vault();
    let server = server(&mut vault, "Jogos")?;
    let me = vault.load(server, &Default::default())?.public_key();
    let clip = Clip::encode(&[[123, -442]; 1000])?;
    let digest = clip.sha256();
    Sounds::store(&mut vault, server, &clip, false)?;
    let index = scope(Some(server));
    let key = blake3::hash(clip.bytes()).to_hex().to_string();
    let mut before = Store::load(&vault)?;
    let reference = now() - 3600;
    before
        .indexes
        .get_mut(&index)
        .unwrap()
        .cache
        .get_mut(&key)
        .unwrap()
        .last_used = reference;
    before.commit()?;
    let target = new.0.join("Servidores");
    assert_eq!(vault.relocate(&target)?, 0);
    let mut vault = old.vault();
    assert_eq!(vault.load(server, &Default::default())?.public_key(), me);
    assert_eq!(Sounds::verify(&mut vault, server, &[digest])?, vec![digest]);
    let moved = Store::load(&vault)?;
    assert_eq!(moved.indexes[&index].cache[&key].last_used, reference);
    assert!(moved.object(&key).starts_with(&target));
    fs::write(moved.object(&key), b"damaged")?;
    assert!(Sounds::verify(&mut vault, server, &[digest])?.is_empty());
    assert!(Sounds::load(&mut vault, server, digest)?.is_none());
    Sounds::store(&mut vault, server, &clip, false)?;
    assert_eq!(
        Sounds::load(&mut vault, server, digest)?.unwrap().bytes(),
        clip.bytes()
    );
    let mut store = Store::load(&vault)?;
    store.trim(now(), 0);
    assert!(!store.indexes[&index].cache.contains_key(&key));
    let mut store = Store::load(&vault)?;
    store.trim(now() + u64::from(store.policy.days) * 86_400, u64::MAX);
    assert!(!store.indexes[&index].cache.contains_key(&key));
    Ok(())
}
