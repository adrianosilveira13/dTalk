use super::*;
use crate::soundboard::{Catalog, Icon, MAX_FRAMES, Permissions, category};
use iroh::SecretKey;

fn change(name: &str, frames: u32) -> Change {
    Change::Slot {
        slot: 0,
        sound: Some(Track {
            labels: Labels {
                name: name.into(),
                category: "Jogos".into(),
                icon: Icon::Emoji(0),
            },
            hash: [42; 32],
            frames,
        }),
    }
}

#[test]
fn signatures_bind_author_server_and_permission_scope() -> Result<()> {
    let owner = SecretKey::generate();
    let other = SecretKey::generate();
    let (s, a) = (owner.public(), other.public());
    let valid = Record::create(s, &other, 1, change("Meu som", MAX_FRAMES as u32))?;
    assert!(Record::open(s, s, valid.signed.clone()).is_err());
    assert!(Record::open(a, a, valid.signed.clone()).is_err());
    let mut forged = valid.signed;
    forged.data = Record::create(
        s,
        &other,
        2,
        Change::Slot {
            slot: 0,
            sound: None,
        },
    )?
    .signed
    .data;
    assert!(Record::open(s, a, forged).is_err());
    assert!(
        Record::create(
            s,
            &other,
            1,
            Change::Rules {
                permissions: Permissions::default()
            }
        )
        .is_err()
    );
    assert!(Record::create(s, &other, 0, change("Escolha", 1)).is_err());
    assert!(Record::create(s, &other, 1, change("Escolha", 0)).is_err());
    assert!(Record::create(s, &other, 1, change("Escolha", MAX_FRAMES as u32 + 1)).is_err());
    Ok(())
}

#[test]
fn tombstones_block_replay_even_after_restart_and_other_writers_use_separate_slots() -> Result<()> {
    let owner = SecretKey::generate();
    let guest = SecretKey::generate();
    let server = owner.public();
    let mut catalog = Catalog::default();
    let make = |k: &SecretKey, v: u64, c| Record::create(server, k, v, c);
    let remove = || Change::Slot {
        slot: 0,
        sound: None,
    };
    catalog.insert(make(&guest, 1, change("Som", 960))?)?;
    catalog.insert(make(&owner, 50, remove())?)?;
    catalog.refresh();
    assert_eq!(catalog.view.sounds.len(), 1);
    assert_eq!(catalog.view.sounds[0].id.author, guest.public());
    assert!(catalog.insert(make(&guest, 1, remove())?).is_err());
    catalog.insert(make(&guest, 2, remove())?)?;
    let mut back = Catalog::restore(server, catalog.snapshot(), |_| true)?;
    assert!(!back.insert(make(&guest, 1, change("Som", 960))?)?);
    assert!(back.view.sounds.is_empty());
    assert_eq!(back.vacant(guest.public())?, 0);
    back.insert(make(&guest, 3, change("Novo som", 960))?)?;
    assert!(!back.insert(make(&guest, 2, remove())?)?);
    back.refresh();
    assert_eq!(back.view.sounds[0].labels.name, "Novo som");
    let filtered = Catalog::restore(server, back.snapshot(), |k| k == server)?;
    assert!(filtered.view.sounds.is_empty());
    Ok(())
}

#[test]
fn invalid_labels_photos_and_reserved_categories_are_rejected() {
    for bad in ["Todos", "TODOS", "\u{202e}nome", "   ", &"x".repeat(37)] {
        assert!(category(bad).is_none());
    }
    let mut labels = Labels {
        name: "Música".into(),
        category: "Música".into(),
        icon: Icon::Emoji(255),
    };
    assert!(labels.validate().is_err());
    labels.icon = Icon::Photo(encode([0; 16]).into());
    assert!(labels.validate().is_err());
    labels.icon = Icon::Emoji(1);
    labels.name = "x".repeat(33);
    assert!(labels.validate().is_err());
}

#[test]
fn full_category_list_does_not_drop_the_link_or_accept_padded_deletes() -> Result<()> {
    let owner = SecretKey::generate();
    let other = SecretKey::generate();
    let server = owner.public();
    let mut catalog = Catalog::default();
    let make = |n| {
        Record::create(
            server,
            &other,
            n,
            Change::Category {
                name: format!("Som {n}"),
            },
        )
    };
    for n in 1..=128 {
        assert!(catalog.receive(make(n)?)?);
    }
    assert!(!catalog.receive(make(129)?)?);
    assert!(catalog.insert(make(129)?).is_err());
    let deleted = Record::create(
        server,
        &other,
        130,
        Change::Slot {
            slot: 1,
            sound: None,
        },
    )?;
    let mut padded = decode(&deleted.signed.data)?;
    padded.resize(1025, b' ');
    let signed = Signed {
        data: encode(&padded),
        sig: encode(crate::identity::sign(&other, "soundboard", &padded)),
    };
    assert!(Record::open(server, other.public(), signed).is_err());
    assert!(catalog.receive(deleted)?);
    Ok(())
}
