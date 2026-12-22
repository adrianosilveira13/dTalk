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
            "modal":page.dialog.as_ref().is_some_and(|d|!d.in_chat()),"messages":page.messages.len(),
            "drafts":page.drafts.values().filter(|s|!s.is_empty()).count(),
        });
        let choices = page.mesh.as_ref().map_or_else(
            || page.prefs.network_choices(),
            |mesh| mesh.view().info.choices,
        );
        state["chatCard"] = page.dialog.as_ref().is_some_and(|d| d.in_chat()).into();
        state["cardInside"] = page
            .chat_ui
            .anchor
            .zip(page.chat_ui.card_bounds)
            .is_some_and(|((_, area, editor), card)| {
                area.contains_rect(card) && card.bottom() <= editor.top() + 0.5
            })
            .into();
        state["threadSplit"] = page.chat_ui.split.into();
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
            state["protectionFailures"] = view.security.failed.len().into();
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
        if (tag.starts_with("hub-") || tag.starts_with("pkg-") || tag.starts_with("pv-"))
            && let Some(mesh) = &page.mesh
        {
            page.hub.record(&mut state, &mesh.view());
            if let Some(Dialog::Hub(form)) = &page.dialog {
                form.record(&mut state);
            }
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
        let thread = page.thread();
        let chat = &page.chat_ui;
        let rows = page.thread_messages();
        let reading = page.prefs.appearance.reading;
        state["chatFont"] = reading.font_size.into();
        state["chatGap"] = reading.gap.into();
        state["chatCompact"] = reading.compact.into();
        state["chatMultiline"] = reading.multiline.into();
        state["hideTyping"] = reading.hide_typing.into();
        state["ignoreBroadcast"] = reading.ignore_broadcast.into();
        state["desktopAlerts"] = reading.desktop_alerts.into();
        state["desktopDot"] = self.notifications.unread.into();
        state["desktopCandidates"] = self.notifications.candidates.into();
        state["channelMentions"] = page
            .messages
            .iter()
            .filter(|m| {
                m.author == page.me && chat::model::Audience::parse(chat::model::body(m)).is_some()
            })
            .count()
            .into();
        state["smallEmoji"] = reading.small_emoji.into();
        state["multilinePosts"] = rows
            .iter()
            .filter(|m| m.text == "Primeira\nSegunda")
            .count()
            .into();
        state["chatSkipped"] = chat.skipped().into();
        state["formatTools"] = chat.format.into();
        state["draftPreview"] = (chat.format && chat.preview_text).into();
        state["chatOffset"] = (chat.qa_scroll as u32).into();
        state["chatLimit"] = chat.limit.into();
        let marks = chat.marks.get(&thread);
        let (draft_file, files, pictures, busy) = chat.files.observation(page.draft_key());
        state["expectedDraft"] = page
            .drafts
            .get(&page.draft_key())
            .is_some_and(|s| match page.draft_key() {
                chat::model::DraftKey {
                    thread: Thread::Room(_),
                    topic: Some(_),
                } => s == "Tópico local 3921",
                chat::model::DraftKey {
                    thread: Thread::Room(_),
                    ..
                } => s == "Base 8721",
                _ => s == "PV privado 4392",
            })
            .into();
        state["draftPending"] = marks.is_some_and(|m| m.draft_changed.is_some()).into();
        state["rememberDrafts"] = marks.is_some_and(|m| m.remember_drafts).into();
        state["textDrafts"] = page.text_drafts(thread).len().into();
        state["draftFile"] = draft_file.into();
        state["draftFiles"] = chat.files.draft_count(page.draft_key()).into();
        let (selected, renamed, hidden) = chat.files.queue_sample(page.draft_key());
        state["draftIndex"] = selected.into();
        state["draftSample"] = renamed.into();
        state["draftHidden"] = hidden.into();
        state["sampleFirst"] = rows
            .iter()
            .filter_map(|m| peer_rooms::attachment::Info::parse(chat::model::body(m)))
            .next()
            .is_some_and(|(caption, info)| {
                caption == "Paisagens para escolher" && info.name == "Farol à noite.png"
            })
            .into();
        state["fileBusy"] = busy.into();
        state["files"] = files.into();
        state["pictures"] = pictures.into();
        state["localMessages"] = page.qa_private_count().into();
        state["hiddenChats"] = page
            .chat_ui
            .marks
            .values()
            .filter(|m| m.hidden)
            .count()
            .into();
        state["savedMessages"] = marks.map_or(0, |m| m.saved.len()).into();
        state["keptFiles"] = marks.map_or(0, |m| m.kept.len()).into();
        state["sharedPins"] = rows.iter().filter(|m| m.pinned).count().into();
        state["extraEmoji"] = rows
            .iter()
            .flat_map(|m| &m.reactions)
            .filter(|r| moxim::core::emoji::extra_icon(r.icon))
            .count()
            .into();
        state["pinnedMessages"] = marks.map_or(0, |m| m.pinned.len()).into();
        state["dueReminders"] = page.due_reminders().into();
        state["messageReminders"] = marks.map_or(0, |m| m.reminders.len()).into();
        state["mentionsOnly"] = marks.is_some_and(|m| m.mentions_only).into();
        state["newTopics"] = marks.map_or(0, |m| m.activity.len()).into();
        state["pendingChat"] = marks.map_or(0, |m| m.pending.len()).into();
        state["favoriteChat"] = page.is_favorite(thread).into();
        state["topicPosts"] = rows
            .iter()
            .filter(|m| {
                chat::model::split(&m.text)
                    .0
                    .and_then(chat::model::Reference::topic)
                    .is_some()
            })
            .count()
            .into();
        state["topicQuiet"] = rows
            .iter()
            .filter(|m| {
                matches!(
                    chat::model::split(&m.text).0,
                    Some(chat::model::Reference::TopicReply(_, _, false))
                )
            })
            .count()
            .into();
        let (audio, playing, progress) = chat.files.preview_state();
        state["voiceNote"] = page.recording_note().into();
        state["audioReady"] = audio.into();
        state["audioPlaying"] = playing.into();
        state["audioAt"] = progress.into();
        if let Some(Dialog::Conversation { panel, .. }) = &page.dialog
            && let chat::Panel::Read(reader) = panel.as_ref()
        {
            let (rows, count) = reader.observation();
            state["textLines"] = rows.into();
            state["textHits"] = count.into();
        }
        if let Some(Dialog::Conversation { panel, .. }) = &page.dialog
            && let chat::Panel::Preview(view) = panel.as_ref()
        {
            let (index, count, zoom) = view.observation;
            state["galleryImage"] = index.into();
            state["galleryCount"] = count.into();
            state["galleryZoom"] = zoom.into();
            state["galleryExpanded"] = view.expanded.into();
        }
        state["stampDraft"] = page
            .drafts
            .get(&page.draft_key())
            .is_some_and(|d| d.starts_with("<t:") && d.ends_with(":f>"))
            .into();
        state["emojiTone"] = chat.emoji_tone.into();
        state["emojiGesture"] = page
            .drafts
            .get(&page.draft_key())
            .is_some_and(|d| d == "👋🏾")
            .into();
        state["emojiChoice"] = page
            .drafts
            .get(&page.draft_key())
            .is_some_and(|d| d == "🐙")
            .into();
        state["emojiCombined"] = rows.last().is_some_and(|m| m.text == "👋🏾 🐙").into();
        if let Some(Dialog::Emoji(picker)) = &page.dialog {
            let (tab, items) = picker.observation();
            state["emojiCategory"] = tab.into();
            state["emojiChoices"] = items.into();
        }
        state["emojiText"] = page
            .drafts
            .get(&page.draft_key())
            .is_some_and(|d| d == "🚀🔥")
            .into();
        state["shortcutQuote"] = rows.last().is_some_and(|m| m.text == "> Olá, mundo").into();
        state["shortcutShrug"] = rows.last().is_some_and(|m| m.text.contains("ツ")).into();
        state["draftUnderline"] = page
            .drafts
            .get(&page.draft_key())
            .is_some_and(|s| s.starts_with("__") && s.ends_with("__") && s.len() > 4)
            .into();
        state["focusedMessage"] = chat
            .cursor
            .and_then(|c| c.id)
            .and_then(|id| rows.iter().position(|m| m.id == id))
            .map_or(0, |n| n + 1)
            .into();
        state["quotedChat"] = page
            .drafts
            .get(&page.draft_key())
            .is_some_and(|s| {
                s.starts_with("rascunho\n> @Alex")
                    && s.ends_with("••••\n")
                    && !s.contains("escolhi")
            })
            .into();
        state["draftChars"] = page
            .drafts
            .get(&page.draft_key())
            .map_or(0, |s| s.chars().count())
            .into();
        if let Some(Dialog::Conversation { panel, .. }) = &page.dialog
            && let chat::Panel::Topics(list) = panel.as_ref()
        {
            state["listedTopics"] = list.count.into();
        }
        state["timedMute"] = marks
            .is_some_and(|m| m.muted && m.mute_until > now())
            .into();
        state["mutedTopics"] = marks.map_or(0, |m| m.muted_topics.len()).into();
        state["mutedChat"] = marks.is_some_and(|m| m.muted).into();
        state["revealed"] = marks.map_or(0, |m| m.revealed.len()).into();
        state["openSpoilers"] = marks
            .map_or(0, |m| m.revealed.values().map(|s| s.len()).sum::<usize>())
            .into();
        state["openFileSpoilers"] = marks
            .map_or(0, |m| {
                m.revealed
                    .values()
                    .filter(|s| s.contains(&chat::model::Part::File))
                    .count()
            })
            .into();
        let details = if let Some(Dialog::Conversation { panel, .. }) = &page.dialog
            && let chat::Panel::Details(details) = panel.as_ref()
        {
            Some(details.as_ref())
        } else {
            chat.details.as_deref()
        };
        state["details"] = details.map_or(0, |panel| panel.tab() + 1).into();
        state["detailResults"] = details.map_or(0, |panel| panel.count).into();
        state["webLinkReview"]=matches!(&page.dialog,Some(Dialog::Conversation { panel, .. }) if matches!(panel.as_ref(),chat::Panel::External(url) if url=="https://example.org/Mapa_(Norte)")).into();
        state["chatExpanded"] = (chat.expanded == Some(page.focus)).into();
        state["chatRoom"] = page.focus.into();
        if let Some(Dialog::Conversation { panel, .. }) = &page.dialog
            && let chat::Panel::Forward(form) = panel.as_ref()
        {
            state["forwardTargets"] = form.count().into();
        }
        if let Some(Dialog::Conversation { panel, .. }) = &page.dialog
            && let chat::Panel::Watch(movie) = panel.as_ref()
        {
            let (frames, position, playing, muted, audio) = movie.observation();
            state["movieFrames"] = frames.into();
            state["moviePosition"] = position.into();
            state["moviePlaying"] = playing.into();
            state["movieMuted"] = muted.into();
            state["movieAudio"] = audio.into();
            state["movieExpanded"] = movie.expanded.into();
        }
        state["voiceRoom"] = page.voice.into();
        if let Some(Dialog::Conversation { panel, .. }) = &page.dialog
            && let chat::Panel::Find(finder) = panel.as_ref()
        {
            let (count, private) = finder.observation();
            state["reminderList"] = finder.reminders().into();
            state["found"] = count.into();
            state["includePrivate"] = private.into();
        }
        if let Some(Dialog::Conversation { panel, .. }) = &page.dialog
            && let chat::Panel::Collection(picker) = panel.as_ref()
        {
            let (items, stars, preview, ready) = picker.observation();
            state["stickers"] = items.into();
            state["starredStickers"] = stars.into();
            state["stickerPreview"] = preview.into();
            state["stickersReady"] = ready.into();
        }
        state["stickerPosts"] = rows
            .iter()
            .filter(|m| chat::stickers::split(chat::model::body(m)).1.is_some())
            .count()
            .into();
        state["chatFilter"] = match chat.filter {
            chat::model::Filter::All => "all",
            chat::model::Filter::Saved => "saved",
            chat::model::Filter::Pinned => "pinned",
            chat::model::Filter::Topic(_) => "topic",
            chat::model::Filter::Mentions => "mentions",
            chat::model::Filter::Files => "files",
        }
        .into();
        state["suggesting"] = chat.suggesting.into();
        if chat.suggesting {
            state["suggestions"] = chat.qa_suggestions.0.into();
            state["suggestionPage"] = chat.qa_suggestions.1.into();
            state["suggestionScrolled"] = (chat.qa_suggestions.2 > 0.).into();
            state["selectedSuggestion"] = (chat.suggestion + 1).into();
        }
        state["replying"] = chat.replies.contains_key(&page.draft_key()).into();
        state["chatReplies"] = rows
            .iter()
            .filter(|m| chat::model::Reference::parse(&m.text).is_some())
            .count()
            .into();
        state["chatVotes"] = rows
            .iter()
            .flat_map(|m| &m.reactions)
            .map(|v| v.users.len())
            .sum::<usize>()
            .into();
        let poll = rows
            .last()
            .and_then(|m| chat::model::Poll::parse(chat::model::body(m)));
        state["pollChoices"] = poll.as_ref().map_or(0, |p| p.options.len()).into();
        state["pollMulti"] = poll.as_ref().is_some_and(|p| p.multiple).into();
        state["pollOpen"] = poll.as_ref().is_some_and(|p| p.open(now())).into();
        state["pollHours"] = poll
            .as_ref()
            .map_or(0, |p| p.closes.saturating_sub(now()).div_ceil(3_600_000))
            .into();
        state["chatPolls"] = rows
            .iter()
            .filter(|m| chat::model::Poll::parse(chat::model::body(m)).is_some())
            .count()
            .into();
        state["chatEdited"] = rows.iter().filter(|m| m.edited).count().into();
        state["chatJump"] = chat
            .flash
            .is_some_and(|(_, at)| at.elapsed() < Duration::from_secs(1))
            .into();
        state["chatAway"] = marks.is_some_and(|m| m.away).into();
        let query = chat::model::Query::parse(page.search.as_deref().unwrap_or_default());
        state["chatResults"] = if let Some(marks) = marks {
            rows.iter()
                .filter(|m| query.matches(m, page.me, &page.prefs.profile.name, marks))
                .count()
        } else {
            0
        }
        .into();
        state["lastWords"] = rows
            .last()
            .map_or(0, |m| chat::model::body(m).split_whitespace().count())
            .into();
        state["customGroupName"] = marks
            .is_some_and(|m| {
                !m.group_name.is_empty()
                    && page
                        .direct_profile()
                        .is_some_and(|p| p.name == m.group_name)
            })
            .into();
        state["privateGroup"] = matches!(thread, Thread::Group(_)).into();
        state["chatConnected"] = page.can_send_to(thread).into();
        state["partialDelivery"] = rows
            .iter()
            .filter(|m| {
                m.author == page.me
                    && page
                        .group_delivery(m.id)
                        .is_some_and(|(n, total)| n > 0 && n < total)
            })
            .count()
            .into();
        state["waitingDelivery"] = rows
            .iter()
            .filter(|m| {
                m.author == page.me
                    && page
                        .group_delivery(m.id)
                        .is_some_and(|(n, total)| n < total)
            })
            .count()
            .into();
        state["direct"] = page.direct_profile().is_some().into();
        state["directView"] = page.inbox.open.is_some().into();
        state["typing"] = page.typing_status().is_some().into();
        state["channelSound"] = marks.is_some_and(|m| m.channel_sound).into();
        state["channelPlayed"] = chat.last_channel_sound.is_some().into();
        state["silentRows"] = rows
            .iter()
            .filter(|m| chat::model::contents(&m.text).1)
            .count()
            .into();
        state["silentDraft"] = page
            .drafts
            .get(&page.draft_key())
            .is_some_and(|s| s.starts_with("@silent "))
            .into();
        state["privateUnread"] = page.direct_unread().into();
        state["roomUnread"] = page.unread.values().copied().sum::<u32>().into();
        state["manualUnread"] = marks.is_some_and(|m| m.manual_unread).into();
        state["chatForward"] = rows
            .iter()
            .filter(|m| {
                m.text.starts_with("↪ ") && chat::model::Reference::parse(&m.text).is_none()
            })
            .count()
            .into();
        state["privateMessages"] = if page.direct_profile().is_some() {
            page.thread_messages().len()
        } else {
            0
        }
        .into();
        state["threadDraft"] = page
            .drafts
            .get(&page.draft_key())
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
