use super::*;
use room_model::DirectUpdate;

fn sample() -> (PrivateGroup, [SecretKey; 4]) {
    let [a, b, c, d] = std::array::from_fn(|_| SecretKey::generate());
    let group = PrivateGroup::new(
        SecretKey::generate().public(),
        vec![a.public(), b.public(), c.public()],
    )
    .unwrap();
    (group, [a, b, c, d])
}

fn body(text: &str) -> Body {
    Body::Message {
        profile: Profile {
            name: "Lu".into(),
            avatar: 2,
        },
        text: text.into(),
    }
}

fn issue(log: &mut GroupLog, key: &SecretKey, to: PublicKey, body: Body) -> Result<Frame> {
    let sent = log.publish(key, 91, 23, body)?;
    Ok(log.frame(sent.token, to).unwrap())
}

fn envelope(frame: &mut Frame) -> &mut Envelope {
    let Frame::Deliver { message, .. } = frame else {
        unreachable!()
    };
    Arc::make_mut(message)
}

#[test]
fn recipient_checks_original_bytes_and_ignores_invalid_copies_until_a_good_one_arrives()
-> Result<()> {
    let (group, [a, b, c, d]) = sample();
    let mut alice = GroupLog::new(group.clone());
    let mut bob = GroupLog::new(group.clone());
    let mut caio = GroupLog::new(group.clone());
    let post = issue(&mut alice, &a, b.public(), body("encontro"))?;
    let first = bob.receive(&b, a.public(), post.clone())?;
    let relay = bob.frame(first.token, c.public()).unwrap();
    let target = auth::slot(&group, a.public(), c.public())?;
    let mut altered = relay.clone();
    let message = envelope(&mut altered);
    let mut fields: Letter = serde_json::from_slice(&message.decode(&group)?)?;
    fields.body = body("diferente");
    message.data = encode(serde_json::to_vec(&fields)?).into();
    assert!(caio.receive(&c, b.public(), altered).is_err());
    let mut reformatted = relay.clone();
    let message = envelope(&mut reformatted);
    let mut raw = message.decode(&group)?;
    raw.push(b' ');
    message.data = encode(&raw).into();
    assert!(caio.receive(&c, b.public(), reformatted).is_err());
    let mut missing = relay.clone();
    envelope(&mut missing).tags[target] = None;
    assert!(caio.receive(&c, b.public(), missing).is_err());
    let mut wrong = relay.clone();
    let message = envelope(&mut wrong);
    let raw = message.decode(&group)?;
    message.tags[target] = Some(
        Payload::Message(&raw).issue(&group, &b)?[auth::slot(&group, b.public(), c.public())?],
    );
    assert!(caio.receive(&c, b.public(), wrong).is_err());
    // A recipient cannot make its own unknown local post arrive via a peer.
    assert!(
        GroupLog::new(group.clone())
            .receive(&a, b.public(), relay)
            .is_err()
    );
    assert!(caio.receive(&c, b.public(), post.clone()).is_err());
    assert!(caio.receive(&d, a.public(), post.clone()).is_err());
    assert!(caio.receive(&c, d.public(), post.clone()).is_err());
    for other in [
        PrivateGroup::new(group.server(), vec![a.public(), c.public(), d.public()])?,
        PrivateGroup::new(d.public(), group.members().to_vec())?,
    ] {
        assert!(
            GroupLog::new(other)
                .receive(&c, a.public(), post.clone())
                .is_err()
        );
    }
    assert_eq!(caio.messages().count(), 0);
    caio.receive(&c, a.public(), post)?;
    assert_eq!(caio.messages().next().unwrap().text, "encontro");
    Ok(())
}

#[test]
fn relay_converges_with_pruned_messages_and_intact_receipts() -> Result<()> {
    let (group, [a, b, c, _]) = sample();
    let mut alice = GroupLog::new(group.clone());
    let mut bob = GroupLog::new(group.clone());
    let mut caio = GroupLog::new(group.clone());
    let post = issue(&mut alice, &a, b.public(), body("encontro"))?;
    let token = bob.receive(&b, a.public(), post.clone())?.token;
    let mut relay = bob.frame(token, c.public()).unwrap();
    let tags = &envelope(&mut relay).tags;
    assert!(tags[auth::slot(&group, a.public(), b.public())?].is_none());
    assert!(tags[auth::slot(&group, a.public(), c.public())?].is_some());
    caio.receive(&c, b.public(), relay)?;
    let data = caio.save()?;
    let saved: Saved = serde_json::from_slice(&data)?;
    let Frame::Deliver { message, receipts } = &saved.records[0] else {
        unreachable!()
    };
    assert_eq!(receipts.len(), 2);
    assert!(receipts.iter().all(|r| r.tags.len() == 2));
    assert!(message.tags.iter().all(Option::is_none));
    let restored = GroupLog::load(group.server(), c.public(), group.id(), &data)?;
    assert_eq!(restored.delivery(91), Some((2, 2)));
    assert_eq!(restored.messages().next().unwrap().text, "encontro");
    let version = bob.revision();
    let changes = bob.receive(&b, c.public(), restored.frame(token, b.public()).unwrap())?;
    assert!(changes.changed && changes.update.is_none());
    assert_eq!(version, bob.revision());
    // An already known token can carry confirmations even after every
    // message tag is gone. Receipt authentication remains mandatory.
    let complete = bob.root(91).unwrap().deliver();
    let mut bad = complete.clone();
    let Frame::Deliver { receipts, .. } = &mut bad else {
        unreachable!()
    };
    let caio_index = receipts.iter().position(|r| r.by == c.public()).unwrap();
    let at = auth::slot(&group, c.public(), a.public())?;
    receipts[caio_index].tags[at] =
        Payload::Receipt(&token).issue(&group, &b)?[auth::slot(&group, b.public(), a.public())?];
    assert!(alice.receive(&a, b.public(), bad).is_err());
    assert_eq!(alice.delivery(91), Some((0, 2)));
    let proof = bob.frame(token, a.public()).unwrap();
    let update = alice.receive(&a, b.public(), complete)?;
    assert!(update.changed && update.update.is_none());
    assert_eq!(alice.delivery(91), Some((2, 2)));
    assert!(!alice.receive(&a, b.public(), proof.clone())?.changed);
    assert!(!bob.receive(&b, a.public(), post)?.changed);
    alice.publish(&a, 91, 23, body("outro dia"))?;
    assert!(alice.receive(&a, b.public(), proof).is_err());
    assert_eq!(alice.delivery(91), Some((0, 2)));
    Ok(())
}

#[test]
fn latest_edit_wins_and_an_early_deletion_survives_reopen() -> Result<()> {
    let (group, [a, b, c, _]) = sample();
    let mut alice = GroupLog::new(group.clone());
    let mut bob = GroupLog::new(group.clone());
    let mut caio = GroupLog::new(group.clone());
    let original = issue(&mut alice, &a, b.public(), body("primeira"))?;
    let edit = issue(&mut alice, &a, b.public(), body("segunda"))?;
    let deletion = issue(&mut alice, &a, b.public(), Body::Remove)?;
    assert!(
        matches!(bob.receive(&b,a.public(),edit.clone())?.update,Some((_,DirectUpdate::Message(ref row))) if row.edited && row.text=="segunda")
    );
    assert!(bob.receive(&b, a.public(), original.clone()).is_err());
    assert!(bob.publish(&b, 91, 23, body("substituição")).is_err());
    assert!(matches!(
        bob.receive(&b, a.public(), deletion.clone())?.update,
        Some((_, DirectUpdate::Removed(91)))
    ));
    assert!(caio.receive(&c, a.public(), deletion)?.update.is_none());
    let data = caio.save()?;
    let mut restored = GroupLog::load(group.server(), c.public(), group.id(), &data)?;
    assert!(restored.receive(&c, a.public(), original).is_err());
    assert!(restored.receive(&c, a.public(), edit).is_err());
    assert!(restored.removed(91));
    assert_eq!(restored.messages().count(), 0);
    assert!(GroupLog::load(group.server(), b.public(), group.id(), &data).is_err());
    Ok(())
}

#[test]
fn repeated_reactions_do_not_toggle_and_forgotten_posts_cannot_be_replayed() -> Result<()> {
    let (group, [a, b, c, _]) = sample();
    let mut alice = GroupLog::new(group.clone());
    let mut log = GroupLog::new(group.clone());
    let mut caio = GroupLog::new(group.clone());
    let post = issue(&mut alice, &a, b.public(), body("novidade"))?;
    log.receive(&b, a.public(), post.clone())?;
    caio.receive(&c, a.public(), post.clone())?;
    let reactions = |icons| Body::Reactions {
        owner: a.public(),
        icons,
    };
    let eyes = issue(&mut caio, &c, b.public(), reactions(vec![48]))?;
    log.receive(&b, c.public(), eyes.clone())?;
    let version = log.revision();
    let duplicate = log.receive(&b, c.public(), eyes.clone())?;
    assert!(!duplicate.changed && duplicate.update.is_none());
    assert_eq!(version, log.revision());
    assert_eq!(log.message(91).unwrap().reactions[0].users.len(), 1);
    let none = issue(&mut caio, &c, b.public(), reactions(vec![]))?;
    log.receive(&b, c.public(), none)?;
    assert!(log.receive(&b, c.public(), eyes).is_err());
    assert!(log.message(91).unwrap().reactions.is_empty());
    assert!(
        caio.publish(
            &c,
            91,
            23,
            Body::Reactions {
                owner: b.public(),
                icons: vec![0]
            }
        )
        .is_err()
    );
    let second = alice.publish(&a, 92, 97, body("fica"))?;
    log.receive(
        &b,
        a.public(),
        alice.frame(second.token, b.public()).unwrap(),
    )?;
    log.forget(Some(91));
    let mut reopened = GroupLog::load(group.server(), b.public(), group.id(), &log.save()?)?;
    assert!(reopened.receive(&b, a.public(), post).is_err());
    assert_eq!(reopened.messages().next().unwrap().text, "fica");
    assert!(reopened.removed(91));
    assert_eq!(reopened.inventory(c.public(), true).flatten().count(), 1);
    Ok(())
}
