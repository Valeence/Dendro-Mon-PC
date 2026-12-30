use super::*;
use crate::configuration::{Action as M, Key};
use A::Model as Change;
const DARK: Ink = 0x131311;

impl Panel {
    fn model_library(&mut self, app: &App, b: &crate::configuration::Browser, tab: u8) {
        use crate::catalogue::Shape;
        use crate::configuration::SHOWN;
        self.icon([760, 128, 32, 31], '\u{e72b}', 14, Change(M::Back));
        self.c.text(
            [800, 126, 228, 34],
            if tab == 1 {
                "Cartes graphiques"
            } else {
                "Cartes mères"
            },
            -16,
            WHITE,
        );
        self.field(
            app,
            Field::ModelSearch,
            [761, 167, 270, 36],
            "Marque ou référence…",
        );
        let count = b.matches.len();
        if count == 0 {
            self.c
                .mid([759, 290, 274, 35], "Aucune référence", -16, SOFT);
            self.c.mid(
                [759, 328, 274, 28],
                "Essaie un autre nom ou utilise",
                13,
                SUB,
            );
            self.c
                .mid([759, 350, 274, 28], "l’option « Sur mesure ».", 13, SUB);
            return;
        }
        let end = (b.first + SHOWN).min(count);
        for (row, &i) in b.matches[b.first..end].iter().enumerate() {
            let (name, shape) = &b.models[i];
            let y = 211 + row as i32 * 60;
            let (top, next) = super::text::two_lines(name, 31);
            let detail = match *shape {
                Shape::Gpu { length, fans, .. } => format!(
                    "{length} mm  ·  {fans} ventilateur{}",
                    if fans > 1 { "s" } else { "" }
                ),
                Shape::Board { size } => ["ATX", "Micro-ATX", "Mini-ITX"][size as usize].into(),
            };
            let rect = [759, y, 274, 58];
            let active = app
                .cooling
                .build
                .rows
                .iter()
                .any(|v| v.title.eq_ignore_ascii_case(name));
            let hover = self.bind(rect, Change(M::Pick(i)));
            if hover || active {
                self.c.rect(rect, 8, if active { ACCENT_BG } else { CARD });
            }
            let ink = if active { ACCENT } else { WHITE };
            let dy = if next.is_empty() { 8 } else { 0 };
            self.c.text([769, y + dy, 243, 20], top, -13, ink);
            if !next.is_empty() {
                self.c.text([769, y + 18, 243, 19], next, -13, ink);
            }
            self.c.text([769, y + 35 - dy, 243, 20], detail, 12, SUB);
            self.c.glyph(
                [1006, y + 11, 21, 34],
                '\u{e76c}',
                12,
                if active { ACCENT } else { FADE },
            );
        }
        self.c.rect([764, 516, 264, 1], 0, EDGE);
        self.c.text(
            [769, 522, 161, 31],
            format!("{} – {} sur {}", b.first + 1, end, count),
            13,
            SUB,
        );
        if b.first > 0 {
            self.icon([955, 522, 34, 31], '\u{e70e}', 13, Change(M::Scroll(-5)));
        }
        if end < count {
            self.icon([995, 522, 34, 31], '\u{e70d}', 13, Change(M::Scroll(5)));
        }
    }
    pub(super) fn configuration(&mut self, app: &App, tab: u8) {
        let c = &app.cooling;
        let model = &c.build;
        let cat = &app.inventory.catalogue;
        self.button(
            [769, 50, 112, 39],
            "Annuler",
            Change(M::Cancel),
            false,
            true,
        );
        self.button(
            [892, 50, 152, 39],
            "Enregistrer",
            Change(M::Save),
            true,
            true,
        );
        self.c.panel([748, 117, 296, 444], 14, DARK, EDGE);
        if let Some(b) = &model.browser {
            self.model_library(app, b, tab);
        } else {
            for (i, (x, w, name)) in [
                (760, 76, "Tour"),
                (842, 70, "GPU"),
                (918, 114, "Carte mère"),
            ]
            .into_iter()
            .enumerate()
            {
                self.chip(
                    [x, 130, w, 35],
                    name,
                    Change(M::Tab(i as u8)),
                    tab == i as u8,
                    true,
                );
            }
            let fields = model.prefs.fields(tab);
            for (n, (key, label, value)) in fields.iter().enumerate() {
                let y = 182 + n as i32 * 87;
                self.c.text([765, y, 262, 24], label, -13, SOFT);
                let count = match key {
                    Key::Cooler => Some(model.rig.top_count),
                    Key::Front => Some(model.rig.front_count),
                    _ => None,
                };
                if let Some(active) = count {
                    for value in 0..=3 {
                        self.chip(
                            [902 + 32 * i32::from(value), y, 28, 24],
                            value,
                            Change(M::FanCount(*key, value)),
                            value == active,
                            true,
                        );
                    }
                }
                if matches!(key, Key::Board | Key::Gpu) {
                    let on = self.bind([914, y - 2, 111, 27], Change(M::Browse));
                    self.c.right(
                        [914, y, 111, 24],
                        "Catalogue  ›",
                        -13,
                        if on { WHITE } else { ACCENT },
                    );
                    self.bind([795, y + 27, 202, 45], Change(M::Browse));
                }
                self.c.rect([761, y + 27, 270, 45], 9, CARD);
                self.icon(
                    [762, y + 28, 31, 43],
                    '\u{e76b}',
                    13,
                    Change(M::Step(*key, -1)),
                );
                self.icon(
                    [999, y + 28, 31, 43],
                    '\u{e76c}',
                    13,
                    Change(M::Step(*key, 1)),
                );
                let width = if matches!(key, Key::Board | Key::Gpu) {
                    27
                } else {
                    28
                };
                let (top, bottom) = if *key == Key::Cooler && model.rig.top_count == 3 {
                    value.split_once(" · ").unwrap_or((value.as_str(), ""))
                } else {
                    super::text::two_lines(value, width)
                };
                if bottom.is_empty() {
                    self.c.mid([795, y + 27, 202, 45], value, -13, WHITE);
                } else {
                    self.c.mid([794, y + 28, 204, 21], top, -12, WHITE);
                    self.c.mid([794, y + 48, 204, 21], bottom, -12, WHITE);
                }
            }
            if fields.len() <= 3 {
                let info = if tab == 1 {
                    [
                        "Choisis « Sur mesure » pour régler",
                        "la taille, la finition et le nombre",
                        "de ventilateurs de ta carte.",
                    ]
                } else {
                    [
                        "Choisis « Sur mesure » pour définir",
                        "le format de la carte mère.",
                        "",
                    ]
                };
                for (i, line) in info.into_iter().enumerate() {
                    self.c
                        .text([767, 450 + 21 * i as i32, 258, 21], line, 13, SUB);
                }
            }
            self.c.rect([765, 528, 261, 1], 0, EDGE);
            self.c.mid(
                [754, 530, 283, 28],
                "Glisse pour tourner   ·   Molette pour zoomer",
                11,
                SUB,
            );
        }
        self.c.panel([288, 575, 756, 171], 14, DARK, EDGE);
        let p = match tab {
            1 => crate::chassis::Part::Gpu,
            2 => crate::chassis::Part::Board,
            _ => crate::chassis::Part::Case,
        };
        let item = model.rows.iter().find(|r| r.part == p);
        let caption = item.map_or("Sans carte dédiée", |r| r.title.as_str());
        let status = item.map_or("Maquette", |r| r.source.label());
        self.c.text([307, 584, 538, 32], caption, -18, WHITE);
        self.c.right([849, 584, 174, 31], status, -12, ACCENT);
        let desc = if model.warning {
            "Fichier de maquette illisible. Enregistre pour remplacer les réglages invalides."
                .to_string()
        } else if app.inventory.error.is_some() {
            "Inventaire indisponible. Tu peux personnaliser la maquette ou actualiser les composants."
                .into()
        } else if app.inventory.busy() && !cfg!(test) {
            "Lecture de la configuration Windows…".into()
        } else if tab == 0 {
            "Choisis le nombre de ventilateurs puis le modèle avec les flèches. Le montage est illustratif.".into()
        } else {
            item.map_or_else(
                || "Le circuit graphique intégré reste visible dans Composants.".to_string(),
                |r| r.detail.clone(),
            )
        };
        self.c.text([308, 618, 715, 24], desc, 13, SOFT);
        self.c.rect([308, 653, 716, 1], 0, EDGE);
        self.c.text([308, 661, 285, 23], "PRÉRÉGLAGES", -11, SUB);
        self.chip(
            [308, 691, 123, 37],
            "Automatique",
            Change(M::Automatic),
            false,
            true,
        );
        self.chip(
            [439, 691, 141, 37],
            "Montage 2.8",
            Change(M::Legacy),
            false,
            true,
        );
        self.c.rect([601, 669, 1, 58], 0, EDGE);
        self.c.text([622, 661, 390, 23], "CATALOGUE 3D", -11, SUB);
        self.c.text([622, 691, 277, 37], cat.status(), 13, SOFT);
        self.chip(
            [908, 691, 116, 37],
            if cat.busy() {
                "Lecture…"
            } else {
                "Actualiser"
            },
            Change(M::Catalogue),
            false,
            !cat.busy(),
        );
    }
}
