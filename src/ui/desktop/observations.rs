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
        let state = serde_json::json!({
            "tag":tag, "pid":std::process::id(), "saved":self.saved.len(), "active":pos(self.active),
            "selected":self.active.is_some(),
            "recent":pos(self.recent),"open":self.open.len(), "unreadable":self.unreadable,
            "collectors":self.open.values().filter_map(|p|p.mesh.as_ref()).filter(|c| c.view().info.choices.metrics).count(),
            "reports":self.vault().saved_reports().ok().map(|v|v.len()),
            "connected":self.open.values().filter(|p|p.connected && !p.guilds.is_empty()).count(),
            "calling":pos(self.call()), "voices":self.open.values().filter(|p|p.voice!=0).count(),
            "mics":self.open.values().filter(|p|p.mic()).count(),
            "isolation":page.prefs.noise_isolation,
            "preview":preview.map_or("Idle".to_owned(), |(p, _)| format!("{p:?}")),
            "previewIsolation":preview.map(|(_, enabled)| enabled),
            "decoded":self.call().map_or(0, |key| self.open[&key].stats.decoded_total),
            "broadcasts":self.open.values().filter(|p|p.on_air()).count(),
            "modal":page.dialog.is_some(),"messages":page.messages.len(),
            "drafts":page.drafts.values().filter(|s|!s.is_empty()).count(),
        });
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.home.dir.join("navigation.jsonl"))
        {
            let _ = writeln!(file, "{state}");
        }
    }
}
