use super::*;
use crate::{
    chassis::Part,
    telemetry::{Telemetry, SAMPLES},
};
const TONES: [(Ink, Ink); 3] = [
    (0x82bbff, 0x172638),
    (0x76dbca, 0x16292d),
    (0x76dbca, 0x172b32),
];
impl Panel {
    pub(super) fn telemetry(&mut self, s: &App) {
        let values = Telemetry::values(&s.cooling);
        for (i, (name, part)) in [("CPU", Part::Cpu), ("GPU", Part::Gpu)]
            .into_iter()
            .enumerate()
        {
            let x = if s.fan_grid() { 602 } else { 472 } + i as i32 * 142;
            let b = [x, 59, 132, 32];
            let hover = !s.cooling.mapping_open && self.bind(b, A::InspectPart(part));
            if hover {
                self.c.rect(b, 6, CARD)
            }
            let val = values[i].map_or_else(|| "—".to_string(), |v| format!("{v:.0} °C"));
            self.c.text([x + 5, 59, 28, 32], name, 211, SUB);
            self.c.text([x + 33, 59, 49, 32], val, -14, WHITE);
            self.spark(s, i, [x + 81, 66, 46, 19]);
        }
    }
    pub(super) fn spark(&mut self, s: &App, i: usize, [x, y, w, h]: Box2) {
        if !Telemetry::fresh(&s.cooling) || i == 2 && !s.cooling.linked(6) {
            return;
        }
        let series = s.telemetry.series(i);
        let (ink, fill) = if w <= 46 { (SUB, BG) } else { TONES[i] };
        let mut min = f32::INFINITY;
        let mut max = f32::NEG_INFINITY;
        for v in series.into_iter().flatten() {
            min = min.min(v);
            max = max.max(v);
        }
        if !min.is_finite() {
            return;
        }
        // Éviter qu’un seul tour/minute de variation remplisse toute la hauteur.
        let range = (max - min).max(if i == 2 { 90. } else { 6. });
        let center = (max + min) * 0.5;
        let mut points = [(0, 0); SAMPLES + 2];
        let mut n = 0;
        // La sentinelle ferme le dernier segment, sans relier deux mesures
        // séparées par une pause de détection ou un capteur absent.
        for (j, v) in series.into_iter().chain([None]).enumerate() {
            if let Some(value) = v {
                let px = x + w * j as i32 / (SAMPLES - 1) as i32;
                let py = y + h / 2 - ((value - center) * (h - 6) as f32 / range).round() as i32;
                points[n] = (px, py);
                n += 1;
            } else {
                if n >= 2 {
                    points[n] = (points[n - 1].0, y + h);
                    points[n + 1] = (points[0].0, y + h);
                    if i != 2 && w > 46 {
                        self.c.polygon(&points[..n + 2], fill);
                    }
                    self.c
                        .line(&points[..n], if w <= 46 { 1.15 } else { 1.65 }, ink);
                } else if n == 1 {
                    self.c.dot(points[0].0, points[0].1, 2, ink);
                }
                n = 0;
            }
        }
    }
}
