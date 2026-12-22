//! One selection model for publishing and downloading. A folder refers to
//! a contiguous range in a path-sorted permutation, never a path on disk.
use super::*;
use std::{collections::BTreeSet, ops::Range};

#[derive(Clone)]
struct Leaf {
    path: String,
    key: String,
    size: u64,
    selected: bool,
    locked: bool,
    available: bool,
    received: u64,
}

struct Branch {
    label: String,
    depth: usize,
    range: Range<usize>,
    folder: bool,
}

#[derive(Default)]
pub(super) struct Tree {
    leaves: Vec<Leaf>,
    order: Vec<usize>,
    branches: Vec<Branch>,
    collapsed: BTreeSet<usize>,
    query: String,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub(super) struct Totals {
    pub all: u64,
    pub bytes: u64,
    pub remaining: u64,
    pub count: usize,
    pub missing: usize,
    pub outside: usize,
}

impl Tree {
    pub fn append(&mut self, entries: impl Iterator<Item = (String, u64)>) {
        self.leaves.extend(entries.map(|(path, size)| Leaf {
            key: search_key(&path),
            path,
            size,
            selected: true,
            locked: false,
            available: true,
            received: 0,
        }));
        self.rebuild();
    }

    fn rebuild(&mut self) {
        self.order = (0..self.leaves.len()).collect();
        self.order.sort_by(|&a, &b| {
            self.leaves[a]
                .path
                .split('/')
                .cmp(self.leaves[b].path.split('/'))
        });
        self.collapsed.clear();
        self.branches.clear();
        let mut stack: Vec<usize> = vec![];
        for (pos, &leaf) in self.order.iter().enumerate() {
            let mut parts = self.leaves[leaf].path.split('/').peekable();
            let mut depth = 0;
            while let Some(name) = parts.next() {
                let folder = parts.peek().is_some();
                if folder
                    && let Some(&index) = stack.get(depth)
                    && self.branches[index].label == name
                {
                    self.branches[index].range.end = pos + 1;
                } else {
                    stack.truncate(depth);
                    if folder {
                        stack.push(self.branches.len());
                    }
                    self.branches.push(Branch {
                        label: name.into(),
                        depth,
                        range: pos..pos + 1,
                        folder,
                    });
                }
                depth += 1;
            }
        }
    }

    pub fn for_download(files: &[File]) -> Self {
        let mut tree = Self::default();
        tree.append(files.iter().map(|f| (f.name.clone(), f.size)));
        let editing = files.iter().any(|f| {
            f.download
                .as_ref()
                .is_some_and(|d| d.status != Status::Complete)
        });
        if editing {
            for (entry, f) in tree.leaves.iter_mut().zip(files) {
                entry.selected = f.download.is_some();
            }
        }
        tree.sync(files);
        tree
    }
    pub fn sync(&mut self, files: &[File]) {
        for (leaf, file) in self.leaves.iter_mut().zip(files) {
            leaf.locked = file
                .download
                .as_ref()
                .is_some_and(|d| d.status == Status::Complete);
            leaf.available = file.available;
            leaf.received = file.download.as_ref().map_or(0, |d| d.received);
            if leaf.locked {
                leaf.selected = false;
            }
        }
    }
    pub fn selected(&self) -> impl Iterator<Item = usize> + '_ {
        self.leaves
            .iter()
            .enumerate()
            .filter_map(|(i, l)| (l.selected && !l.locked).then_some(i))
    }
    pub fn contains(&self, i: usize) -> bool {
        self.leaves[i].selected && !self.leaves[i].locked
    }
    pub fn totals(&self) -> Totals {
        let mut t = Totals::default();
        let key = search_key(&self.query);
        for leaf in &self.leaves {
            t.all = t.all.saturating_add(leaf.size);
            if leaf.selected && !leaf.locked {
                t.bytes = t.bytes.saturating_add(leaf.size);
                t.remaining = t
                    .remaining
                    .saturating_add(leaf.size.saturating_sub(leaf.received));
                t.count += 1;
                t.missing += usize::from(!leaf.available);
                t.outside += usize::from(!leaf.key.contains(&key));
            }
        }
        t
    }
    fn eligible(&self, range: Range<usize>, key: &str) -> impl Iterator<Item = usize> {
        self.order[range]
            .iter()
            .copied()
            .filter(move |&i| !self.leaves[i].locked && self.leaves[i].key.contains(key))
    }
    fn toggle(&mut self, range: Range<usize>, key: &str, value: Option<bool>) {
        let indices: Vec<_> = self.eligible(range, key).collect();
        let on = value.unwrap_or_else(|| indices.iter().any(|&i| !self.leaves[i].selected));
        for i in indices {
            self.leaves[i].selected = on;
        }
    }
    fn visible(&self, key: &str) -> Vec<usize> {
        let mut hidden = 0;
        let mut result = vec![];
        for (i, branch) in self.branches.iter().enumerate() {
            if branch.range.start < hidden {
                continue;
            }
            if !key.is_empty()
                && !self.order[branch.range.clone()]
                    .iter()
                    .any(|&j| self.leaves[j].key.contains(key))
            {
                continue;
            }
            result.push(i);
            if branch.folder && self.collapsed.contains(&i) && key.is_empty() {
                hidden = branch.range.end;
            }
        }
        result
    }

    pub fn show(&mut self, ui: &mut Ui, r: Rect) {
        let (x, y, end) = (r.left(), r.top(), r.right());
        let query = rect(x, y, r.width() - 282., 34.);
        input(
            ui,
            query,
            "pkg-filter",
            &mut self.query,
            tr("Buscar por nome ou extensão"),
            100,
        );
        if !self.query.is_empty()
            && icon_btn(
                ui,
                rect(query.right() + 3., y + 2., 29., 30.),
                "pkg-unfilter",
                ic::X,
                tr("Limpar busca"),
                tones().sub,
            )
        {
            self.query.clear();
        }
        let key = search_key(&self.query);
        let all = if key.is_empty() {
            tr("Marcar todos")
        } else {
            tr("Marcar resultados")
        };
        let none = if key.is_empty() {
            tr("Limpar")
        } else {
            tr("Desmarcar")
        };
        if button(
            ui,
            rect(end - 242., y, 133., 34.),
            "pkg-all",
            "",
            all,
            Btn::Soft,
        ) {
            self.toggle(0..self.leaves.len(), &key, Some(true));
        }
        if button(
            ui,
            rect(end - 103., y, 103., 34.),
            "pkg-none",
            "",
            none,
            Btn::Sub,
        ) {
            self.toggle(0..self.leaves.len(), &key, Some(false));
        }
        let visible = self.visible(&key);
        let list = r.with_min_y(y + 43.);
        bg(ui, list, 10, glass(tones().field, 73));
        if visible.is_empty() {
            spoken_text(ui, list, tr("Nenhum arquivo encontrado."));
            middle(
                ui,
                list.center(),
                tr("Nenhum arquivo encontrado."),
                NORMAL,
                13.,
                tones().sub,
            );
        }
        let mut toggle = None;
        rows(
            ui,
            list.shrink(5.),
            ("package-tree", &key),
            34.,
            visible.len(),
            |ui, row, i| {
                let index = visible[i];
                let b = &self.branches[index];
                let start = row.left() + 4. + (b.depth.min(10) as f32) * 16.;
                let y = row.center().y;
                let step = square(pos2(start + 11., y), 24.);
                let selected = self
                    .eligible(b.range.clone(), &key)
                    .filter(|&j| self.leaves[j].selected)
                    .count();
                let n = self.eligible(b.range.clone(), &key).count();
                let mixed = selected > 0 && selected < n;
                let on = n > 0 && selected == n;
                let leaf = &self.leaves[self.order[b.range.start]];
                let locked = !b.folder && leaf.locked;
                let total = self.order[b.range.clone()]
                    .iter()
                    .map(|&j| &self.leaves[j])
                    .filter(|l| l.key.contains(&key))
                    .fold(0_u64, |a, l| a.saturating_add(l.size));
                if b.folder {
                    let collapsed = self.collapsed.contains(&index) && key.is_empty();
                    if key.is_empty()
                        && icon_btn(
                            ui,
                            step,
                            &format!("pkg-expand-{index}"),
                            if collapsed {
                                ic::CARET_RIGHT
                            } else {
                                ic::CARET_DOWN
                            },
                            if collapsed {
                                tr("Expandir pasta")
                            } else {
                                tr("Recolher pasta")
                            },
                            tones().sub,
                        )
                    {
                        if collapsed {
                            self.collapsed.remove(&index);
                        } else {
                            self.collapsed.insert(index);
                        }
                    }
                }
                if b.folder && key.is_empty() {
                    describe_row(ui, index, &["pkg-expand"], &b.label);
                }
                let rect_hit = row.with_min_x(step.right() + 3.);
                let mut child = ui.new_child(UiBuilder::new().id_salt(("tree-line", index)));
                if n == 0 {
                    child.disable();
                }
                let a = action(&child, rect_hit, format!("pkg-mark-{index}"));
                let label = if b.folder {
                    format!("{} · {selected}/{n}", b.label)
                } else {
                    leaf.path.clone()
                };
                let state = if locked {
                    tr("Já salvo")
                } else if !b.folder && !leaf.available {
                    tr("Sem fonte")
                } else {
                    ""
                };
                a.widget_info(|| {
                    WidgetInfo::selected(
                        Role::CheckBox,
                        n > 0,
                        on || locked,
                        format!("{label} · {} {state}", size(total)),
                    )
                });
                if mixed {
                    ui.ctx().accesskit_node_builder(a.id, |node| {
                        node.set_toggled(egui::accesskit::Toggled::Mixed)
                    });
                }
                if a.has_focus() || a.hovered() {
                    bg(ui, rect_hit, 7, tones().over);
                }
                if a.has_focus() {
                    border(ui, rect_hit, 7, accent_ink());
                }
                if n > 0
                    && (a.clicked()
                        || (a.has_focus()
                            && ui
                                .input_mut(|input| input.consume_key(Modifiers::NONE, Key::Space))))
                {
                    toggle = Some(b.range.clone());
                }
                let box_r = square(pos2(rect_hit.left() + 12., y), 17.);
                let color = if locked {
                    GREEN
                } else if n == 0 {
                    tones().muted
                } else {
                    accent_ink()
                };
                if on || mixed || locked {
                    bg(
                        ui,
                        box_r,
                        5,
                        if locked {
                            GREEN.gamma_multiply(0.24)
                        } else {
                            accent_fill()
                        },
                    );
                    glyph(
                        ui,
                        box_r.center(),
                        if mixed { ic::MINUS } else { ic::CHECK },
                        15.,
                        if locked { GREEN } else { Color32::WHITE },
                    );
                } else {
                    border(
                        ui,
                        box_r,
                        5,
                        if a.has_focus() { color } else { tones().muted },
                    );
                }
                let ix = box_r.right() + 17.;
                glyph(
                    ui,
                    pos2(ix, y),
                    if b.folder { ic::FOLDER } else { ic::FILE },
                    18.,
                    if b.folder { GOLD } else { tones().muted },
                );
                let text_right = row.right() - if state.is_empty() { 92. } else { 187. };
                let name = if b.folder {
                    format!("{}  ·  {selected}/{n}", b.label)
                } else {
                    b.label.clone()
                };
                let f = if b.folder { BOLD } else { NORMAL };
                text(
                    ui,
                    pos2(ix + 16., y),
                    Align2::LEFT_CENTER,
                    &fit(ui, &name, (text_right - ix - 19.).max(1.), f, 13.5),
                    f,
                    13.5,
                    if locked { tones().muted } else { tones().fg },
                );
                if !state.is_empty() {
                    tag(
                        ui,
                        rect(row.right() - 184., row.top(), 92., row.height()),
                        state,
                        if locked { GREEN } else { GOLD },
                    );
                }
                text(
                    ui,
                    pos2(row.right() - 7., y),
                    Align2::RIGHT_CENTER,
                    &size(total),
                    NORMAL,
                    12.5,
                    tones().sub,
                );
                tip(a, &label);
            },
        );
        if let Some(range) = toggle {
            self.toggle(range, &key, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filtered_folder_selection_preserves_hidden_files_and_locked_copies() {
        let mut tree = Tree::default();
        tree.append(
            [
                ("Som/Café/1.flac", 210),
                ("Som/Café/2.flac", 230),
                ("Bastidores.mp4", 320),
                ("Som/Café/lido.txt", 40),
            ]
            .map(|(p, n)| (p.into(), n))
            .into_iter(),
        );
        tree.leaves[3].locked = true;
        tree.leaves[3].selected = false;
        tree.leaves[1].received = 100;
        tree.query = ".flac".into();
        assert_eq!(
            tree.totals(),
            Totals {
                all: 800,
                bytes: 760,
                remaining: 660,
                count: 3,
                missing: 0,
                outside: 1
            }
        );
        let folder = tree
            .branches
            .iter()
            .position(|b| b.label == "Café")
            .unwrap();
        tree.toggle(tree.branches[folder].range.clone(), "flac", None);
        assert_eq!(tree.selected().collect::<Vec<_>>(), [2]);
        tree.toggle(0..4, "cafe", Some(true));
        assert_eq!(tree.selected().collect::<Vec<_>>(), [0, 1, 2]);
        tree.collapsed.insert(folder);
        assert_eq!(tree.visible("").len(), 3);
        assert_eq!(tree.visible("flac").len(), 4);
    }
    #[test]
    fn tab_and_space_operate_a_mixed_folder_and_expose_its_state_to_accesskit() {
        use egui::accesskit::Toggled;
        let ctx = Context::default();
        ctx.enable_accesskit();
        crate::ui::theme::fonts(&ctx);
        let mut tree = Tree::default();
        tree.append([("Album/1.flac".into(), 30), ("Album/2.flac".into(), 40)].into_iter());
        tree.leaves[1].selected = false;
        let mut frame = |key: Option<Key>| {
            let mut input = RawInput::default();
            if let Some(key) = key {
                input.events.push(egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                });
                input.events.push(egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                });
            }
            let mut frame = ctx.run_ui(input, |ui| tree.show(ui, rect(8., 8., 700., 365.)));
            frame.textures_delta.clear();
            let update = frame.platform_output.accesskit_update.unwrap();
            let (folder, node) = update
                .nodes
                .iter()
                .find(|(_, node)| {
                    node.role() == egui::accesskit::Role::CheckBox
                        && node.label().is_some_and(|s| s.starts_with("Album ·"))
                })
                .expect("folder accessible by name");
            (*folder == update.focus, node.toggled(), tree.totals().count)
        };
        assert_eq!(frame(None).1, Some(Toggled::Mixed));
        assert!((0..10).any(|_| frame(Some(Key::Tab)).0));
        assert_eq!(frame(Some(Key::Space)).2, 2);
        assert_eq!(frame(None).1, Some(Toggled::True));
        assert_eq!(frame(Some(Key::Space)).2, 0);
        assert_eq!(frame(None).1, Some(Toggled::False));
    }
}
