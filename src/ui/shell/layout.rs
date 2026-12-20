//! The side panes keep their width while sliding. The voice controls need
//! at least 406 points even when both panes are explicitly open.
use super::*;

pub(super) struct Layout {
    pub channels: Rect,
    pub main: Rect,
    pub chat: Rect,
}

impl Layout {
    pub fn new(root: Rect, left: f32, right: f32) -> Self {
        let pad = if root.height() < 640. { 7. } else { 10. };
        let view = root.shrink(pad);
        let w = (root.width() * 0.202).clamp(214., 285.);
        let end = (root.width() * 0.219)
            .clamp(255., 365.)
            .min((view.width() - w - 2. * pad - 406.).max(223.));
        let gap_l = left * (w + pad);
        let gap_r = right * (end + pad);
        let channels = rect(view.left() + gap_l - pad - w, view.top(), w, view.height());
        let chat = rect(view.right() - gap_r + pad, view.top(), end, view.height());
        let main = rect(
            view.left() + gap_l,
            view.top(),
            view.width() - gap_l - gap_r,
            view.height(),
        );
        Self {
            channels,
            main,
            chat,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn panes_never_obscure_the_call_or_move_members_to_the_right() {
        for width in [930., 1000., 1280., 1304., 1620., 1920., 2560.] {
            for h in [562., 660., 830., 1080.] {
                let screen = rect(0., 48., width, h);
                for l in [0., 0.5, 1.] {
                    for r in [0., 0.25, 1.] {
                        let p = Layout::new(screen, l, r);
                        assert!(p.main.width() >= 406.);
                        assert!(p.channels.right() < p.main.left());
                        assert!(p.chat.left() > p.main.right());
                        if l == 1. {
                            assert!(screen.contains_rect(p.channels));
                        }
                        if r == 1. {
                            assert!(screen.contains_rect(p.chat));
                        }
                        assert!(screen.contains_rect(p.main));
                    }
                }
            }
        }
    }
}
