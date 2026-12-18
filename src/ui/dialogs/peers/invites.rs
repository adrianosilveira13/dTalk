use super::*;
use peer_rooms::{Command as PeerCmd, Controller, View};

pub(super) struct Access {
    target: usize,
    expiry: usize,
    single: bool,
}

impl Default for Access {
    fn default() -> Self {
        Self {
            target: 0,
            expiry: 1,
            single: true,
        }
    }
}

const WINDOWS: [(&str, u32); 5] = [
    ("15 minutos", 900),
    ("1 hora", 3600),
    ("24 horas", 86400),
    ("7 dias", 604800),
    ("Sem expiração", 0),
];

fn lifetime(t: &peer_rooms::Ticket) -> String {
    if t.single && t.uses > 0 {
        return "Utilizado".into();
    }
    if t.expires == 0 {
        return "Sem expiração".into();
    }
    let minutes = t.expires.saturating_sub(now()).div_ceil(60000);
    if minutes >= 1440 {
        format!("Vence em {} d", minutes / 1440)
    } else if minutes >= 60 {
        format!("Vence em {} h", minutes / 60)
    } else {
        format!("Vence em {minutes} min")
    }
}

impl App {
    fn access_name(&self, scope: Uid) -> String {
        if scope == 0 {
            "Servidor inteiro".into()
        } else {
            self.channel(scope)
                .map(|r| format!("Só {}", r.name))
                .unwrap_or("Canal removido".into())
        }
    }
    pub(super) fn peer_invites(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        s: &View,
        control: &Controller,
        f: &mut Access,
    ) -> bool {
        if !s.is_owner() {
            return true;
        }
        let (x, y, w) = (r.left(), r.top(), r.width());
        caption(ui, x, y + 113., "ACESSO");
        caption(ui, x + w / 2. + 6., y + 113., "VALIDADE DO CONVITE");
        f.target = f.target.min(self.rooms.len());
        let selected = |n: usize| self.rooms.get(n.wrapping_sub(1)).map_or(0, |r| r.id);
        let old = (f.target, f.expiry, f.single);
        cycle(
            ui,
            rect(x, y + 130., w / 2. - 6., 38.),
            "scope",
            &self.access_name(selected(f.target)),
            self.rooms.len() + 1,
            &mut f.target,
        );
        cycle(
            ui,
            rect(x + w / 2. + 6., y + 130., w / 2. - 6., 38.),
            "duration",
            WINDOWS[f.expiry].0,
            WINDOWS.len(),
            &mut f.expiry,
        );
        row_switch(
            ui,
            rect(x, y + 180., w, 28.),
            "Uso único, para um dispositivo",
            &mut f.single,
        );
        let scope = selected(f.target);
        if old != (f.target, f.expiry, f.single) {
            self.peer_code = None;
        }
        paragraph(
            ui,
            rect(x, y + 219., w, 48.),
            "Fique online na primeira entrada. O convidado verá o histórico dos canais permitidos e poderá voltar depois que o convite vencer.",
            13.,
            SUB,
        );
        if button(
            ui,
            rect(x, y + 268., w / 2. - 6., 40.),
            "generate-p2p",
            ic::KEY,
            "Gerar convite",
            Btn::Main,
        ) {
            self.peer_code = None;
            if let Err(e) = control.request(PeerCmd::Invite {
                scope,
                single: f.single,
                lifetime_secs: WINDOWS[f.expiry].1,
            }) {
                self.notify(e.to_string());
            }
            ui.ctx().request_repaint_after(Duration::from_millis(80));
        }
        let copy = rect(x + w / 2. + 6., y + 268., w / 2. - 6., 40.);
        if let Some(code) = &self.peer_code {
            if button(ui, copy, "copy-p2p", ic::COPY, "Copiar convite", Btn::Soft) {
                if !self.qa {
                    ui.ctx().copy_text(code.clone());
                }
                self.notify("Convite copiado. Envie em privado.");
            }
        } else {
            bg(ui, copy, 9, FIELD);
            middle(
                ui,
                copy.center(),
                "Gere um código para copiar",
                BOLD,
                12.6,
                MUTED,
            );
        }
        caption(ui, x, y + 340., "CONVITES DESTE SERVIDOR");
        label(
            ui,
            pos2(x, y + 363.),
            "Revogar impede novas entradas. Para remover um membro, use Acessos.",
            12.4,
            MUTED,
        );
        let list = rect(x, y + 383., w, 117.);
        if s.tickets.is_empty() {
            bg(ui, list, 9, BODY);
            middle(
                ui,
                list.center(),
                "Nenhum convite vigente",
                NORMAL,
                13.,
                MUTED,
            );
            return false;
        }
        let mut child = ui.new_child(UiBuilder::new().id_salt("tickets").max_rect(list));
        child.set_clip_rect(list);
        ScrollArea::vertical()
            .id_salt("issued-tickets")
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                for t in s.tickets.iter().rev() {
                    let (row, _) = ui
                        .allocate_exact_size(vec2(ui.available_width() - 9., 52.), Sense::hover());
                    bg(ui, row, 8, FIELD);
                    let c = row.left_center() + vec2(15., 0.);
                    strong(
                        ui,
                        c - vec2(0., 10.),
                        &fit(
                            ui,
                            &self.access_name(t.scope),
                            row.width() - 160.,
                            BOLD,
                            13.,
                        ),
                        13.,
                        FG,
                    );
                    let desc = format!(
                        "{}    ·    {}    ·    {} {}",
                        if t.single { "Único" } else { "Reutilizável" },
                        lifetime(t),
                        t.uses,
                        if t.uses == 1 { "uso" } else { "usos" }
                    );
                    label(ui, c + vec2(0., 10.), &desc, 12., MUTED);
                    let b = rect(row.right() - 107., row.top() + 8., 98., 36.);
                    if button(
                        ui,
                        b,
                        &format!("revoke-{}", t.id),
                        "",
                        "Revogar",
                        Btn::Ghost,
                    ) {
                        self.peer_code = None;
                        let _ = control.request(PeerCmd::Revoke { ticket: t.id });
                    }
                }
            });
        false
    }

    pub(super) fn access_list(&mut self, ui: &mut Ui, r: Rect, s: &View) -> bool {
        if !s.is_owner() {
            return true;
        }
        let (x, y, w) = (r.left(), r.top(), r.width());
        caption(ui, x, y + 115., "DISPOSITIVOS AUTORIZADOS");
        paragraph(
            ui,
            rect(x, y + 133., w, 48.),
            "Cada entrada representa uma identidade. Confira a chave antes de bloquear alguém. O nome pode mudar.",
            13.,
            SUB,
        );
        let list = rect(x, y + 187., w, 253.);
        if s.members.is_empty() {
            bg(ui, list, 11, BODY);
            glyph(ui, list.center() - vec2(0., 22.), ic::USER_PLUS, 32., LILAC);
            middle(
                ui,
                list.center() + vec2(0., 21.),
                "Os convidados aparecerão aqui após a primeira entrada.",
                NORMAL,
                13.,
                MUTED,
            );
        } else {
            let mut child = ui.new_child(UiBuilder::new().id_salt("members-p2p").max_rect(list));
            child.set_clip_rect(list);
            ScrollArea::vertical()
                .id_salt("p2p-users")
                .auto_shrink([false, false])
                .show(&mut child, |ui| {
                    for m in s.members.iter() {
                        let (row, _) = ui.allocate_exact_size(
                            vec2(ui.available_width() - 9., 57.),
                            Sense::hover(),
                        );
                        bg(ui, row, 8, FIELD);
                        let p = row.left_center() + vec2(33., 0.);
                        ui.painter().circle_filled(
                            p - vec2(16., 0.),
                            4.,
                            if m.online { GREEN } else { MUTED },
                        );
                        let name = m.name.as_deref().unwrap_or("Dispositivo");
                        let title = format!(
                            "{}   ·   {}",
                            name,
                            if m.online { "Online" } else { "Offline" }
                        );
                        strong(
                            ui,
                            p - vec2(0., 10.),
                            &fit(ui, &title, row.width() - 210., BOLD, 13.5),
                            13.5,
                            FG,
                        );
                        let key = m.device.to_string();
                        let detail = format!("{}   ·   {}", &key[..16], self.access_name(m.scope));
                        label(
                            ui,
                            p + vec2(0., 11.),
                            &fit(ui, &detail, row.width() - 185., NORMAL, 12.),
                            12.,
                            MUTED,
                        );
                        if icon_btn(
                            ui,
                            square(row.right_center() - vec2(135., 0.), 32.),
                            &format!("member-key-{}", m.id),
                            ic::COPY,
                            "Copiar chave pública deste dispositivo",
                            SUB,
                        ) {
                            ui.ctx().copy_text(key);
                            self.notify("Chave pública copiada.");
                        }
                        if button(
                            ui,
                            rect(row.right() - 112., row.top() + 10., 105., 37.),
                            &format!("block-{}", m.id),
                            ic::USER_MINUS,
                            "Bloquear",
                            Btn::Ghost,
                        ) {
                            self.dialog = Some(Dialog::Confirm(Confirm::Kick(m.id)));
                        }
                    }
                });
        }
        paragraph(
            ui,
            rect(x, y + 456., w, 43.),
            "Bloqueios valem ao receber a atualização. Uma parte desconectada da rede pode levar algum tempo para sincronizar.",
            12.6,
            MUTED,
        );
        false
    }
}
