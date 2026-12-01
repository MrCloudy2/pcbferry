//! The copper layers where KiCad leaves a via's pad out (`remove_unused_layers`), worked out
//! the way KiCad's `PCB_VIA::FlashLayer` does. A layer keeps its pad when the via is joined to a
//! zone there (`zone_layer_connections`, as KiCad saved them), when it is the via's first or last
//! layer and `keep_end_layers` says so, or when an item of the via's net that is connected to the
//! via reaches that layer: a track or arc on it, another via that spans it, a pad that is on it
//! (a plated through-hole pad spans every layer). Items are connected when their copper collides
//! on a layer they share (overlap, not just touch, as KiCad's `Collide` has it), the via counting
//! as its drill only on the layers it may leave out.

use std::collections::HashMap;

use crate::kicad::{rotate, Board, Nm, Pad, PadKind, PadShape, Pt, Via};

/// Grid cell for the index: big enough that a via and what touches it fall in a 3x3 block
const CELL: Nm = 1_000_000;

/// Tracks, arcs and vias by grid cell, for finding what touches a via
pub struct Index<'a> {
    b: &'a Board,
    segs: HashMap<(&'a str, i64, i64), Vec<Seg>>,
    vias: HashMap<(i64, i64), Vec<usize>>,
}

#[derive(Clone, Copy)]
struct Seg {
    a: Pt,
    b: Pt,
    half_width: Nm,
    net: usize,
}

fn cell(p: Pt) -> (i64, i64) {
    (p.x.div_euclid(CELL), p.y.div_euclid(CELL))
}

impl<'a> Index<'a> {
    pub fn new(b: &'a Board) -> Index<'a> {
        let mut segs: HashMap<(&str, i64, i64), Vec<Seg>> = HashMap::new();
        let mut add = |layer: &'a str, s: Seg| {
            let (x0, y0) = cell(Pt {
                x: s.a.x.min(s.b.x) - s.half_width,
                y: s.a.y.min(s.b.y) - s.half_width,
            });
            let (x1, y1) = cell(Pt {
                x: s.a.x.max(s.b.x) + s.half_width,
                y: s.a.y.max(s.b.y) + s.half_width,
            });
            if (x1 - x0 + 1) * (y1 - y0 + 1) > 400 {
                // a long piece: cut into pieces about a cell long, each indexed in the cells round it
                let n = (s.a.x - s.b.x).abs().max((s.a.y - s.b.y).abs()) / CELL + 1;
                for i in 0..n {
                    let at = |k: i64| Pt {
                        x: s.a.x + (s.b.x - s.a.x) * k / n,
                        y: s.a.y + (s.b.y - s.a.y) * k / n,
                    };
                    let (p, q) = (at(i), at(i + 1));
                    let (cx, cy) = cell(Pt {
                        x: (p.x + q.x) / 2,
                        y: (p.y + q.y) / 2,
                    });
                    let k = 1 + s.half_width / CELL;
                    for dx in -k..=k {
                        for dy in -k..=k {
                            segs.entry((layer, cx + dx, cy + dy)).or_default().push(s);
                        }
                    }
                }
                return;
            }
            for cx in x0..=x1 {
                for cy in y0..=y1 {
                    segs.entry((layer, cx, cy)).or_default().push(s);
                }
            }
        };
        for t in &b.tracks {
            add(
                &t.layer,
                Seg {
                    a: t.start,
                    b: t.end,
                    half_width: t.width / 2,
                    net: t.net,
                },
            );
        }
        for a in &b.arcs {
            // an arc as its two chords through the midpoint: close enough for touching a via
            for (p, q) in [(a.start, a.mid), (a.mid, a.end)] {
                add(
                    &a.layer,
                    Seg {
                        a: p,
                        b: q,
                        half_width: a.width / 2,
                        net: a.net,
                    },
                );
            }
        }
        let mut vias: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (i, v) in b.vias.iter().enumerate() {
            vias.entry(cell(v.at)).or_default().push(i);
        }
        Index { b, segs, vias }
    }

    /// The via's span as indexes into the board's copper layers, top first
    fn span(&self, v: &Via) -> Option<(usize, usize)> {
        let cu = &self.b.copper;
        let i0 = cu.iter().position(|c| *c == v.top)?;
        let i1 = cu.iter().position(|c| *c == v.bottom)?;
        Some((i0.min(i1), i0.max(i1)))
    }

    /// The via's copper radius on layer `i`: its drill where KiCad may leave the pad out
    fn radius(&self, v: &Via, span: (usize, usize), i: usize) -> f64 {
        let flashed = !v.remove_unused || (v.keep_end_layers && (i == span.0 || i == span.1));
        if flashed {
            v.size as f64 / 2.0
        } else {
            v.drill as f64 / 2.0
        }
    }

    fn near<'s, T: 's>(
        &'s self,
        at: Pt,
        get: impl Fn(i64, i64) -> Option<&'s Vec<T>>,
    ) -> impl Iterator<Item = &'s T> {
        let (cx, cy) = cell(at);
        let cells: Vec<_> = (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dy| (cx + dx, cy + dy)))
            .filter_map(|(x, y)| get(x, y))
            .collect();
        cells.into_iter().flatten()
    }

    /// The copper layers, of the via's span, that KiCad draws no pad on
    pub fn removed(&self, v: &Via) -> Vec<String> {
        if !v.remove_unused || v.net == 0 {
            return Vec::new();
        }
        let Some(span) = self.span(v) else {
            return Vec::new();
        };
        let cu = &self.b.copper;
        let mut keep = vec![false; cu.len()];
        for (i, l) in cu.iter().enumerate().take(span.1 + 1).skip(span.0) {
            if v.keep_end_layers && (i == span.0 || i == span.1) {
                keep[i] = true;
            }
            if v.zone_layers.iter().any(|z| z == l) {
                keep[i] = true;
            }
            // a track or arc of the net reaching the via on this layer
            let r = self.radius(v, span, i);
            if self
                .near(v.at, |x, y| self.segs.get(&(l.as_str(), x, y)))
                .any(|s| s.net == v.net && dist(v.at, s.a, s.b) < r + s.half_width as f64)
            {
                keep[i] = true;
            }
        }
        // another via of the net touching this one on a layer both have: it keeps the pad
        // on every layer it spans
        for &j in self.near(v.at, |x, y| self.vias.get(&(x, y))) {
            let w = &self.b.vias[j];
            if std::ptr::eq(w, v) || w.net != v.net {
                continue;
            }
            let Some(ws) = self.span(w) else { continue };
            let d = len(v.at, w.at);
            let (lo, hi) = (span.0.max(ws.0), span.1.min(ws.1));
            if (lo..=hi).any(|i| d < self.radius(v, span, i) + self.radius(w, ws, i)) {
                for k in keep.iter_mut().take(ws.1 + 1).skip(ws.0) {
                    *k = true;
                }
            }
        }
        // a pad of the net touching the via on a layer both have
        for p in self.b.footprints.iter().flat_map(|f| &f.pads) {
            if p.net != v.net {
                continue;
            }
            let layers: Vec<usize> = if p.kind == PadKind::Thru {
                (0..cu.len()).collect()
            } else {
                cu.iter().position(|c| p.on(c)).into_iter().collect()
            };
            let common: Vec<usize> = layers
                .iter()
                .copied()
                .filter(|i| (span.0..=span.1).contains(i))
                .collect();
            let Some(r) = common
                .iter()
                .map(|&i| self.radius(v, span, i))
                .reduce(f64::max)
            else {
                continue;
            };
            if pad_dist(p, v.at) < r {
                for i in layers {
                    keep[i] = true;
                }
            }
        }
        (span.0..=span.1)
            .filter(|&i| !keep[i])
            .map(|i| cu[i].clone())
            .collect()
    }
}

fn len(a: Pt, b: Pt) -> f64 {
    ((a.x - b.x) as f64).hypot((a.y - b.y) as f64)
}

/// Distance from p to the segment a-b
fn dist(p: Pt, a: Pt, b: Pt) -> f64 {
    let (px, py, ax, ay, bx, by) = (
        p.x as f64, p.y as f64, a.x as f64, a.y as f64, b.x as f64, b.y as f64,
    );
    let (dx, dy) = (bx - ax, by - ay);
    let l2 = dx * dx + dy * dy;
    let t = if l2 == 0.0 {
        0.0
    } else {
        (((px - ax) * dx + (py - ay) * dy) / l2).clamp(0.0, 1.0)
    };
    ((px - ax - t * dx).powi(2) + (py - ay - t * dy).powi(2)).sqrt()
}

/// Distance from p to the pad's copper (negative inside); a custom pad by its anchor
fn pad_dist(p: &Pad, at: Pt) -> f64 {
    let centre = Pt {
        x: p.at.x + rotate(p.offset, p.rot).x,
        y: p.at.y + rotate(p.offset, p.rot).y,
    };
    let q = rotate(
        Pt {
            x: at.x - centre.x,
            y: at.y - centre.y,
        },
        -p.rot,
    );
    let (qx, qy) = ((q.x as f64).abs(), (q.y as f64).abs());
    let (hx, hy) = (p.size.x as f64 / 2.0, p.size.y as f64 / 2.0);
    // a rectangle of half sizes hx, hy with corners rounded by r
    let rounded = |r: f64| {
        let (ex, ey) = (qx - (hx - r), qy - (hy - r));
        ex.max(0.0).hypot(ey.max(0.0)) + ex.max(ey).min(0.0) - r
    };
    match p.shape {
        PadShape::Circle => (qx).hypot(qy) - hx,
        PadShape::Oval => rounded(hx.min(hy)),
        PadShape::RoundRect => rounded(p.rratio * 2.0 * hx.min(hy)),
        PadShape::Custom if p.anchor_circle => (qx).hypot(qy) - hx,
        _ => rounded(0.0),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn pads_are_left_out_where_kicad_leaves_them_out() {
        let via = |x: f64, y: f64, extra: &str| {
            format!(
                r#"(via (at {x} {y}) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (remove_unused_layers yes) {extra} (net 1 "GND"))"#
            )
        };
        let keep = "(keep_end_layers yes)";
        let src = format!(
            r#"(kicad_pcb (version 20241229) (generator "pcbnew")
  (layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (6 "In2.Cu" signal) (2 "B.Cu" signal))
  (net 0 "") (net 1 "GND")
  (footprint "x" (layer "F.Cu") (at 60 10.5)
    (pad "1" thru_hole circle (at 0 0) (size 1 1) (drill 0.5) (layers "*.Cu") (net 1 "GND")))
  {a} (segment (start 10.1 10) (end 12 10) (width 0.2) (layer "In1.Cu") (net 1 "GND"))
  {b} (segment (start 18 10.3) (end 22 10.3) (width 0.2) (layer "In1.Cu") (net 1 "GND"))
  {c} (segment (start 30 10) (end 32 10) (width 0.2) (layer "F.Cu") (net 1 "GND"))
  {d} {e} {f} {g} {h}
  (via (at 80 10) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (net 1 "GND")))"#,
            // a track ends inside the via on In1
            a = via(10.0, 10.0, keep),
            // a track crosses the via's pad but not its drill: not joined
            b = via(20.0, 10.0, keep),
            // a zone joins it on In2, a track on F.Cu; B.Cu has nothing
            c = via(30.0, 10.0, r#"(zone_layer_connections "In2.Cu")"#),
            // overlapping vias join on F.Cu and so keep their pads everywhere
            d = via(40.0, 10.0, keep),
            e = via(40.0, 10.5, keep),
            // vias that only touch are not joined
            f = via(50.0, 10.0, keep),
            g = via(50.0, 10.6, keep),
            // a through-hole pad of its net overlaps it
            h = via(60.0, 10.0, keep),
        );
        let b = crate::kicad::read(&src).unwrap();
        let index = super::Index::new(&b);
        let removed: Vec<Vec<String>> = b.vias.iter().map(|v| index.removed(v)).collect();
        let s = |l: &[&str]| l.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(removed[0], s(&["In2.Cu"]));
        assert_eq!(removed[1], s(&["In1.Cu", "In2.Cu"]));
        assert_eq!(removed[2], s(&["In1.Cu", "B.Cu"]));
        assert_eq!(removed[3], s(&[]));
        assert_eq!(removed[4], s(&[]));
        assert_eq!(removed[5], s(&["In1.Cu", "In2.Cu"]));
        assert_eq!(removed[6], s(&["In1.Cu", "In2.Cu"]));
        assert_eq!(removed[7], s(&[]));
        // no remove_unused_layers: every pad stays
        assert_eq!(removed[8], s(&[]));
    }
}
