//! Debug builds record counts and positions only, never group names, keys,
//! messages, invitation contents or devices.
use super::*;
use std::io::Write;
impl Desktop {
    pub(super) fn observe(&self, tag: &str) {
        let pos = |id: Option<KeyId>| {
            self.saved
                .iter()
                .position(|s| Some(s.server) == id)
                .map_or(0, |i| i + 1)
        };
        let page = self.current();
        let preview = page.dialog.as_ref().and_then(Dialog::test_phase);
        let mut state = serde_json::json!({
            "tag":tag, "pid":std::process::id(), "saved":self.saved.len(), "active":pos(self.active),
            "selected":self.active.is_some(),
            "recent":pos(self.recent),"open":self.open.len(), "unreadable":self.unreadable,
            "collectors":self.open.values().filter_map(|p|p.mesh.as_ref()).filter(|c| c.view().info.choices.metrics).count(),
            "reports":self.vault().saved_reports().ok().map(|v|v.len()),
            "connected":self.open.values().filter(|p|p.connected && !p.guilds.is_empty()).count(),
            "calling":pos(self.call()), "voices":self.open.values().filter(|p|p.voice!=0).count(),
            "mics":self.open.values().filter(|p|p.mic()).count(),
            "settings":page.settings_page(),
            "testAlias":page.prefs.profile.name.ends_with("Lima"),
            "voiceMode":page.prefs.voice.mode,
            "echo":page.prefs.voice.processing().echo,
            "gain":page.prefs.voice.processing().gain,
            "isolation":page.prefs.voice.processing().isolation,
            "defaultsIsolation":self.home.prefs.voice.processing().isolation,
            "gameKeys":page.prefs.game_keys,"avatar":page.prefs.profile.avatar,
            "voiceVolume":(page.prefs.voice_volume*100.).round() as i32,
            "gameVolume":(page.prefs.game_volume*100.).round() as i32,
            "inputSelected":!page.prefs.microphone.is_empty(),"outputSelected":!page.prefs.output.is_empty(),
            "height":page.prefs.quality.height,"fps":page.prefs.quality.fps,
            "liveHeight":page.live().map(|l|l.quality.height),
            "liveFps":page.live().map(|l|l.quality.fps),
            "cursor":page.prefs.cursor,"chatOpen":page.chat_open,
            "reconnects":self.call().and_then(|k|self.open[&k].mesh.as_ref().map(|m|m.view().totals.reconnects)),
            "preview":preview.map_or("Idle".to_owned(), |p| format!("{p:?}")),
            "previewIsolation":preview.map(|_| page.prefs.voice.processing().isolation),
            "decoded":self.call().map_or(0, |key| self.open[&key].stats.decoded_total),
            "broadcasts":self.open.values().filter(|p|p.on_air()).count(),
            "modal":page.dialog.is_some(),"messages":page.messages.len(),
            "drafts":page.drafts.values().filter(|s|!s.is_empty()).count(),
        });
        let choices = page.mesh.as_ref().map_or_else(
            || page.prefs.network_choices(),
            |mesh| mesh.view().info.choices,
        );
        state["updatePhase"] = self.updates.phase().into();
        state["language"] = moxim::i18n::CODES[usize::from(moxim::i18n::language())].into();
        state["theme"] = page.prefs.appearance.palette.into();
        state["reducedMotion"] = page.prefs.appearance.reduced.into();
        state["tour"] = self.tour.is_some().into();
        state["tourStep"] = self.tour.as_ref().map(onboarding::Tour::step).into();
        state["privacy"] = page.privacy_screen().into();
        state["relayOnly"] = choices.relay_only.into();
        state["verified"] = page
            .mesh
            .as_ref()
            .map_or(0, |m| m.view().security.verified.len())
            .into();
        if let Some(mesh) = &page.mesh {
            let view = mesh.view();
            state["identityChanges"] = view.security.changes.len().into();
            state["relayStatus"] = format!("{:?}", view.security.relay).into();
        }
        state["blocked"] = page
            .mesh
            .as_ref()
            .map_or(0, |m| m.view().security.blocked.len())
            .into();
        state["editing"] = page.editing.is_some().into();
        state["searching"] = page.search.is_some().into();
        state["roomCount"] = page.rooms.len().into();
        state["compact"] = page.compact.into();
        state["membersOpen"] = (!page.compact && page.members_open).into();
        state["matches"] = page
            .roster()
            .iter()
            .filter(|p| search_key(&p.profile.name).contains(&search_key(&page.member_filter)))
            .count()
            .into();
        state["nameSaved"] = (page.prefs.profile.name == "Alex Lima QA").into();
        state["settingsMoved"] = page.checks.settings_moved.into();
        state["channelsScrolled"] = (page.checks.channel_scroll > 1.).into();
        state["membersScrolled"] = (page.checks.member_scroll > 1.).into();
        let members = page.roster();
        if let Some((mib, days, cached, rows)) = page.folder.observation() {
            state["cacheMiB"] = mib.into();
            state["cacheDays"] = days.into();
            state["cacheBytes"] = cached.into();
            state["fileRows"] = rows.into();
        }
        let (visible, sharing, received) = page.photo.observation();
        state["photo"] = visible.into();
        state["sharePhoto"] = sharing.into();
        state["crop"] = page.crop.is_some().into();
        if tag.starts_with("server-") {
            let live = page.guild();
            let saved = self.saved.first();
            state["serverIcon"] = live.map(|s| s.icon).into();
            state["serverPhoto"] = live.is_some_and(|s| s.photo.is_some()).into();
            state["savedServerIcon"] = saved.map(|s| s.icon).into();
            state["savedServerPhoto"] = saved.is_some_and(|s| s.photo.is_some()).into();
            state["serverMatches"] = live
                .zip(saved)
                .is_some_and(|(a, b)| a.name == b.name && a.icon == b.icon && a.photo == b.photo)
                .into();
            state["serverRenamed"] = saved.is_some_and(|s| s.name == "Orbit QA").into();
            state["cropError"] = page.crop.as_ref().is_some_and(|e| e.failed()).into();
            state["serverDraft"] =
                matches!(&page.dialog, Some(Dialog::Create(form)) if form.preview_photo()).into();
        }
        if let Some(Dialog::Soundboard(board)) = &page.dialog
            && let Some(mesh) = &page.mesh
        {
            board.record(&mut state, &mesh.view(), page);
        }
        if page.voice != 0 && page.focus == page.voice {
            page.wall.record(&mut state);
            if let Some(Dialog::Wallpaper(editor)) = &page.dialog {
                editor.record(&mut state);
            }
            state["wallEditor"] = matches!(page.dialog, Some(Dialog::Wallpaper(_))).into();
            let (stage, dock, cards) = (page.checks.stage, page.checks.dock, page.checks.cards);
            state["stageX"] = stage.center().x.into();
            state["dockX"] = dock.center().x.into();
            state["cardsX"] = cards.center().x.into();
            state["stageWidth"] = stage.width().into();
            state["dockWidth"] = dock.width().into();
            state["cardsWidth"] = cards.width().into();
            state["dockFits"] = (stage.contains_rect(dock) && dock.contains_rect(cards)).into();
        }
        state["memberPhotos"] = received.into();
        state["downloadPhotos"] = page.prefs.files.download_photos.into();
        state["shareCachedPhotos"] = page.prefs.files.share_cached_photos.into();
        state["downloadSounds"] = page.prefs.files.download_sounds.into();
        state["shareCachedSounds"] = page.prefs.files.share_cached_sounds.into();
        state["boardLevel"] = page.overrides.board.master.into();
        state["triggers"] = page.checks.triggers.into();
        state["playingEffects"] = page.effects.playing().into();
        state["pausedEffects"] = page.effects.paused_count().into();
        state["effectPlaying"] = (page.effects.playing() != 0).into();
        state["mutedEffects"] = page.overrides.board.muted.len().into();
        state["wind"] = page.wind.len().into();
        state["memberCount"] = members.len().into();
        state["offline"] = members
            .iter()
            .filter(|m| m.status == peer_rooms::Availability::Offline)
            .count()
            .into();
        state["away"] = members
            .iter()
            .filter(|m| m.status == peer_rooms::Availability::Away)
            .count()
            .into();
        state["remoteAway"] = members
            .iter()
            .filter(|m| m.id != page.me && m.status == peer_rooms::Availability::Away)
            .count()
            .into();
        state["direct"] = page.direct_profile().is_some().into();
        state["directView"] = page.inbox.open.is_some().into();
        state["typing"] = page.typing_profile().is_some().into();
        state["privateUnread"] = page.direct_unread().into();
        state["privateMessages"] = if page.direct_profile().is_some() {
            page.thread_messages().len()
        } else {
            0
        }
        .into();
        state["threadDraft"] = page
            .drafts
            .get(&page.thread())
            .is_some_and(|draft| !draft.is_empty())
            .into();
        if let Some(Dialog::Share(picker)) = &page.dialog {
            state["gallery"] = picker.observation();
        }
        state["quality"] = self.quality.observation();
        state["diagnostic"] = matches!(page.dialog, Some(Dialog::Quality)).into();
        state["owner"] = page.admin().into();
        state["adminPanel"] = matches!(page.dialog, Some(Dialog::PeerLive(_))).into();
        state["recovery"] = matches!(page.dialog, Some(Dialog::PeerRecovery(_))).into();
        state["metricsPanel"] = matches!(page.dialog, Some(Dialog::PeerReports(_))).into();
        state["help"] = serde_json::json!(choices.help);
        state["upload"] = choices.mbps.into();
        state["followPC"] = (choices.mbps == peer_rooms::Choices::FOLLOW_PC).into();
        state["sharePercent"] = page.prefs.forward_percent.unwrap_or(0).into();
        state["pcLimit"] = page.upload.status().ceiling_kbps.unwrap_or(0).into();
        state["quota"] = choices.limit_mib.into();
        state["unlimitedQuota"] = choices.session_limit_bytes().is_none().into();
        state["metrics"] = choices.metrics.into();
        if let Some(room) = page.channel(page.voice) {
            state["people"] = room.members.len().into();
            state["screens"] = room.broadcasts.len().into();
            state["watching"] = room.selected().map(|s| s.quality.height).into();
            state["strip"] = page.strip.position().into();
        }
        let (menu, level) = page
            .quick_audio
            .as_ref()
            .map_or(("closed", false), |q| q.checkpoint());
        state["quickAudio"] = menu.into();
        state["inputLevel"] = level.into();
        state["inputVolume"] = ((page.prefs.input_volume * 100.).round() as i32).into();
        state["outputVolume"] = ((page.prefs.output_volume * 100.).round() as i32).into();
        state["deaf"] = page.deaf().into();
        state["micStatus"] = (page.voice != 0).then(|| page.mic_status().0).into();
        state["soundVolume"] = ((page.prefs.sounds.volume * 100.).round() as i32).into();
        state["sounds"] = audio::Sound::ALL
            .iter()
            .filter(|&&s| page.prefs.sounds.enabled(s))
            .count()
            .into();
        state["pushToTalk"] = page.prefs.talk.enabled.into();
        state["talkChanged"] = (page.prefs.talk.key != TalkKey::default()).into();
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.home.dir.join("navigation.jsonl"))
        {
            let _ = writeln!(file, "{state}");
        }
    }
}
