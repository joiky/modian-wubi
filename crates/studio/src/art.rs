//! Small, font-independent paintings. The 120 × 72 drawing area is anchored
//! to the right, leaving the name on the left and keeping circles round.
use eframe::egui::{Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, vec2};
use modian_core::appearance::{Motif, Palette};
use std::f32::consts::{PI, TAU};

pub fn paint(painter: &Painter, rect: Rect, motif: Motif, palette: Palette) {
    if !rect.is_positive() || !painter.clip_rect().intersects(rect) {
        return;
    }

    let scale = (rect.height() / 72.).min(rect.width() / 168.);
    let art = Art {
        pen: painter.with_clip_rect(rect),
        origin: rect.right_center() - vec2(120., 36.) * scale,
        scale,
        colors: palette,
    };
    match motif {
        Motif::Ink => art.ink(),
        Motif::Bamboo => art.bamboo(),
        Motif::Waves => art.waves(),
        Motif::Plum => art.plum(),
        Motif::Lantern => art.lanterns(),
        Motif::Moon => art.moon(),
        Motif::Mountain => art.mountains(),
        Motif::Cloud => art.clouds(),
        Motif::Seal => art.seal(),
        Motif::Weave => art.weave(),
        Motif::Lotus => art.lotus(),
        Motif::Snow => art.snow(),
        Motif::Ginkgo => art.ginkgo(),
    }
}

type Point = (f32, f32);

struct Art {
    pen: Painter,
    origin: Pos2,
    scale: f32,
    colors: Palette,
}

fn tint(rgb: u32, alpha: u8) -> Color32 {
    let [_, r, g, b] = rgb.to_be_bytes();
    Color32::from_rgba_unmultiplied(r, g, b, alpha)
}

fn polar((x, y): Point, angle: f32, radius: f32) -> Point {
    (x + radius * angle.cos(), y + radius * angle.sin())
}

impl Art {
    fn at(&self, (x, y): Point) -> Pos2 {
        self.origin + vec2(x, y) * self.scale
    }

    fn dot(&self, center: Point, radius: f32, color: Color32) {
        self.pen
            .circle_filled(self.at(center), radius * self.scale, color);
    }

    fn oval(&self, center: Point, rx: f32, ry: f32, color: Color32) {
        self.pen.add(Shape::ellipse_filled(
            self.at(center),
            vec2(rx, ry) * self.scale,
            color,
        ));
    }

    fn line(&self, path: &[Point], width: f32, color: Color32) {
        let stroke = Stroke::new(width * self.scale, color);
        if let &[a, b] = path {
            self.pen.line_segment([self.at(a), self.at(b)], stroke);
        } else {
            self.pen
                .line(path.iter().map(|&p| self.at(p)).collect(), stroke);
        }
    }

    fn fill(&self, points: &[Point], color: Color32) {
        self.pen.add(Shape::convex_polygon(
            points.iter().map(|&p| self.at(p)).collect(),
            color,
            Stroke::NONE,
        ));
    }

    // Join paired edges as a strip. This also handles non-convex silhouettes
    // such as a ridge fading into mist and the split tips of a ginkgo leaf.
    fn wash(&self, edges: impl Iterator<Item = (Point, Point)>, a: Color32, b: Color32) {
        let mut mesh = Mesh::default();
        let count = edges.size_hint().0;
        // Unlike Shape paths, custom meshes need their own one-pixel fringe.
        // Fade across the strip so the ink edge follows its changing normal.
        let pixel = 0.85 / self.pen.pixels_per_point();
        mesh.reserve_vertices(count * 4);
        mesh.reserve_triangles(count.saturating_sub(1) * 6);
        for (top, bottom) in edges {
            let i = mesh.vertices.len() as u32;
            let (top, bottom) = (self.at(top), self.at(bottom));
            let fringe = (top - bottom).normalized() * pixel;
            mesh.colored_vertex(top + fringe, Color32::TRANSPARENT);
            mesh.colored_vertex(top, a);
            mesh.colored_vertex(bottom, b);
            mesh.colored_vertex(bottom - fringe, Color32::TRANSPARENT);
            if i > 0 {
                for j in i..i + 3 {
                    mesh.add_triangle(j - 4, j - 3, j);
                    mesh.add_triangle(j, j - 3, j + 1);
                }
            }
        }
        self.pen.add(Shape::mesh(mesh));
    }

    // A pointed leaf or petal, with the widest section shifted toward its base.
    fn leaf(&self, (x, y): Point, (u, v): Point, width: f32, color: Color32) {
        let (dx, dy) = (u - x, v - y);
        let k = width / dx.hypot(dy);
        let point = |t: f32, w: f32| (x + t * dx - k * w * dy, y + t * dy + k * w * dx);
        self.fill(
            &[
                (x, y),
                point(0.17, 0.7),
                point(0.44, 1.),
                point(0.72, 0.76),
                (u, v),
                point(0.63, -0.43),
                point(0.35, -0.54),
                point(0.15, -0.41),
            ],
            color,
        );
    }

    fn ink(&self) {
        let p = &self.colors;
        let center = (72., 36.);
        self.dot(center, 31., tint(p.ink, 12));
        // A broken ink circle with a broad loaded start and two dry bristles.
        let brush = |t: f32, offset: f32| {
            let angle = -0.8 - 5.58 * t;
            let start = (t * 18.).min(1.);
            let pressure = (start * (2. - start) * (1. - t)).sqrt() * (5.9 + 1.2 * (12. * t).sin());
            let radius = 23. + 1.4 * (angle * 3.).sin() + pressure * offset;
            polar(center, angle, radius)
        };
        for (outer, inner, opacity) in [(1., -0.65, 239), (1.42, 1.14, 135), (-0.84, -1.07, 176)] {
            self.wash(
                (0..=56).map(|i| {
                    let t = i as f32 / 56.;
                    (brush(t, outer), brush(t, inner))
                }),
                tint(p.ink, opacity),
                tint(p.accent, opacity),
            );
        }
        for (x, y, r) in [
            (38., 48., 3.2),
            (32., 56., 1.4),
            (40., 41., 1.),
            (28., 49., 0.9),
            (94., 17., 1.75),
        ] {
            self.dot((x, y), r, tint(p.ink, 196));
        }
        self.dot(center, 6.5, tint(p.detail, 238));
        self.dot((70., 34.), 1.2, tint(p.paper, 174));
    }

    fn bamboo(&self) {
        let p = &self.colors;
        self.dot((65., 35.), 26., tint(p.paper, 145));
        for (base, slope, w, alpha) in [
            (58., -0.25, 3., 66),
            (84., -0.15, 5., 220),
            (98., 0.28, 4., 150),
        ] {
            let x = |y| base + slope * (72. - y);
            for y in [-4., 23., 50.] {
                self.line(
                    &[(x(y), y), (x(y + 24.), y + 24.)],
                    w,
                    tint(p.accent, alpha),
                );
                self.line(
                    &[(x(y) - w * 0.7, y - 1.5), (x(y) + w * 0.7, y - 1.5)],
                    1.6,
                    tint(p.ink, alpha),
                );
                self.line(
                    &[(x(y) - 1., y), (x(y + 24.) - 1., y + 24.)],
                    0.8,
                    tint(p.paper, 90),
                );
            }
        }
        self.line(
            &[(81., 50.), (64., 36.), (47., 30.), (30., 29.)],
            1.55,
            tint(p.ink, 215),
        );
        self.line(
            &[(76., 23.), (93., 14.), (108., 13.)],
            1.25,
            tint(p.ink, 220),
        );
        self.line(
            &[(105., 48.), (96., 40.), (84., 35.)],
            1.2,
            tint(p.ink, 178),
        );
        for (base, tips, c) in [
            ((42., 30.), [(18., 39.), (30., 51.), (22., 24.)], p.accent),
            ((54., 33.), [(35., 18.), (49., 12.), (45., 58.)], p.ink),
            ((66., 38.), [(56., 60.), (69., 65.), (62., 15.)], p.accent),
            ((94., 14.), [(108., 32.), (92., 36.), (106., -3.)], p.ink),
            ((97., 40.), [(83., 59.), (100., 67.), (111., 54.)], p.accent),
        ] {
            for (tip, alpha) in tips.into_iter().zip([216, 177, 125]) {
                self.leaf(base, tip, 3.1, tint(c, alpha));
            }
        }
    }

    fn waves(&self) {
        let p = &self.colors;
        self.dot((77., 25.), 13., tint(p.detail, 216));
        for (x, y, w) in [(41., 24., 21.), (51., 28., 25.), (88., 17., 19.)] {
            self.line(&[(x, y), (x + w, y)], 1.4, tint(p.paper, 212));
        }
        // Offset rows of concentric fans, each obscuring the row behind.
        for row in 0..4 {
            let y = 41. + 12. * row as f32;
            for col in 0..=2 + row / 2 {
                let x = 62. - 15. * row as f32 + 30. * col as f32;
                let center = (x, y);
                let color = tint(p.accent, [94, 137, 181, 226][row]);
                self.dot(center, 15., tint(p.soft, 255));
                for r in [14.6, 10.9, 7.2] {
                    self.pen.circle_stroke(
                        self.at(center),
                        r * self.scale,
                        Stroke::new(1.65 * self.scale, color),
                    );
                }
                self.dot(center, 4., color);
            }
        }
    }

    fn plum(&self) {
        let p = &self.colors;
        self.fill(
            &[
                (124., 54.),
                (94., 42.),
                (72., 27.),
                (109., 37.),
                (124., 42.),
            ],
            tint(p.ink, 224),
        );
        self.line(
            &[(89., 36.), (67., 26.), (54., 25.), (36., 14.)],
            3.1,
            tint(p.ink, 225),
        );
        for path in [
            [(96., 41.), (85., 20.), (92., 7.)],
            [(85., 21.), (76., 16.), (72., 7.)],
            [(71., 28.), (57., 38.), (36., 39.)],
            [(62., 35.), (54., 47.), (53., 54.)],
            [(56., 25.), (48., 27.), (37., 21.)],
            [(111., 46.), (99., 54.), (81., 58.)],
        ] {
            self.line(&path, 1.45, tint(p.ink, 203));
        }
        for (x, y, r, tilt) in [
            (46., 20., 6., 0.4),
            (66., 27., 9., 0.2),
            (90., 13., 6.7, 0.8),
            (89., 55., 7.8, 0.),
            (54., 44., 5.5, 0.6),
        ] {
            let center = (x, y);
            for i in 0..5 {
                let a = i as f32 * TAU / 5. + tilt;
                self.dot(polar(center, a, r * 0.58), r * 0.46, tint(p.accent, 226));
            }
            self.dot(center, r * 0.34, tint(p.detail, 255));
            for i in 0..5 {
                self.dot(
                    polar(center, i as f32 * TAU / 5. + tilt, r * 0.29),
                    0.72,
                    tint(p.paper, 255),
                );
            }
        }
        for pt in [(36., 14.), (36., 39.), (73., 8.), (53., 54.)] {
            self.dot(pt, 2.4, tint(p.accent, 217));
        }
        self.leaf((25., 47.), (19., 51.), 2.4, tint(p.accent, 163));
        self.leaf((42., 60.), (34., 59.), 2.5, tint(p.accent, 112));
    }

    fn lanterns(&self) {
        let p = &self.colors;
        for (x, y, s) in [(48., 20., 0.63), (87., 30., 1.)] {
            let at = |u: f32, v: f32| (x + u * s, y + v * s);
            self.line(&[(x, 0.), at(0., -16.)], 1.4, tint(p.detail, 227));
            self.dot((x, y), 29. * s, tint(p.accent, 18));
            self.dot((x, y), 23. * s, tint(p.accent, 28));
            self.oval((x, y), 20. * s, 16.5 * s, tint(p.accent, 255));
            self.oval((x, y), 14. * s, 16. * s, tint(p.detail, 44));
            for radius in [-14., -6., 6., 14.] {
                let rib: [_; 13] = std::array::from_fn(|i| {
                    let a = (i as f32 - 6.) * 0.205;
                    at(radius * a.cos(), 16. * a.sin())
                });
                self.line(&rib, 1.1 * s, tint(p.on_accent, 148));
            }
            for v in [-16., 16.] {
                self.line(&[at(-7., v), at(7., v)], 3.4 * s, tint(p.detail, 255));
                self.line(
                    &[at(-8., v * 0.88), at(8., v * 0.88)],
                    s,
                    tint(p.on_accent, 238),
                );
            }
            self.line(&[at(0., 17.), at(0., 28.)], 1.4 * s, tint(p.detail, 255));
            self.dot(at(0., 22.), 2.25 * s, tint(p.accent, 244));
            self.fill(
                &[at(0., 24.), at(-3., 35.), at(3., 35.)],
                tint(p.accent, 245),
            );
            self.line(&[at(-2., 28.), at(2., 28.)], 1.25 * s, tint(p.detail, 255));
        }
        for pt in [(28., 40.), (38., 58.), (64., 49.), (109., 9.), (104., 58.)] {
            self.dot(pt, 1.35, tint(p.detail, 189));
        }
    }

    fn star(&self, (x, y): Point, r: f32, color: Color32) {
        self.leaf((x, y - r), (x, y + r), r * 0.28, color);
        self.leaf((x - r * 0.8, y), (x + r * 0.8, y), r * 0.25, color);
    }

    fn moon(&self) {
        let p = &self.colors;
        let center = (81., 24.);
        for (r, alpha) in [(29., 15), (23., 31), (17., 250)] {
            self.dot(center, r, tint(p.detail, alpha));
        }
        self.dot((80., 23.), 15.5, Color32::from_white_alpha(81));
        self.dot((87., 19.), 4.4, tint(p.soft, 47));
        self.dot((89., 26.), 1.9, tint(p.soft, 52));
        for (x, y, r) in [
            (40., 18., 3.6),
            (55., 11., 2.),
            (106., 34., 2.9),
            (32., 35., 1.8),
        ] {
            self.star((x, y), r, tint(p.ink, 211));
        }
        for (x, y, w) in [
            (17., 46., 98.),
            (20., 54., 39.),
            (29., 60., 37.),
            (93., 58., 16.),
        ] {
            self.line(&[(x, y), (x + w, y)], 1.1, tint(p.accent, 83));
        }
        for (x, y, w) in [
            (64., 46., 34.),
            (68., 49., 23.),
            (79., 52., 16.),
            (66., 55., 21.),
            (76., 59., 14.),
            (73., 64., 10.),
            (80., 68., 5.),
        ] {
            self.line(&[(x, y), (x + w, y)], 1.4, tint(p.detail, 188));
        }
        // A single battened sail.
        self.line(&[(22., 57.), (56., 57.)], 1., tint(p.accent, 133));
        self.fill(
            &[(26., 51.), (54., 51.), (49., 56.), (33., 56.)],
            tint(p.ink, 216),
        );
        self.line(&[(40., 32.), (40., 52.)], 1.3, tint(p.ink, 211));
        self.fill(
            &[(42., 34.), (50., 41.), (52., 49.), (42., 49.)],
            tint(p.accent, 227),
        );
        self.line(&[(42., 43.), (50., 43.)], 1., tint(p.soft, 224));
    }

    fn ridge(&self, crest: &[Point], bottom: f32, top: Color32, base: Color32) {
        self.wash(crest.iter().map(|&(x, y)| ((x, y), (x, bottom))), top, base);
    }

    fn mountains(&self) {
        let p = &self.colors;
        self.dot((45., 17.), 8.75, tint(p.detail, 230));
        self.ridge(
            &[
                (3., 56.),
                (12., 49.),
                (29., 31.),
                (37., 36.),
                (52., 24.),
                (67., 37.),
                (86., 12.),
                (95., 21.),
                (100., 19.),
                (121., 34.),
            ],
            56.,
            tint(p.accent, 114),
            tint(p.muted, 0),
        );
        self.ridge(
            &[
                (14., 65.),
                (22., 60.),
                (51., 39.),
                (59., 42.),
                (70., 32.),
                (89., 43.),
                (111., 22.),
                (122., 31.),
            ],
            65.,
            tint(p.accent, 177),
            tint(p.accent, 6),
        );
        self.ridge(
            &[(0., 72.), (32., 54.), (42., 56.), (61., 67.), (72., 73.)],
            74.,
            tint(p.accent, 202),
            tint(p.ink, 93),
        );
        self.ridge(
            &[
                (46., 73.),
                (67., 60.),
                (81., 57.),
                (93., 46.),
                (108., 46.),
                (121., 37.),
            ],
            75.,
            tint(p.ink, 222),
            tint(p.accent, 177),
        );
        let roof = tint(p.ink, 246);
        for x in [95., 104.] {
            self.line(&[(x, 39.), (x, 47.)], 1.8, roof);
        }
        self.fill(&[(95., 40.), (99.5, 32.), (104., 40.)], roof);
        self.line(
            &[(89., 37.), (94., 39.), (105., 39.), (110., 37.)],
            1.8,
            roof,
        );
        self.line(&[(99.5, 31.), (99.5, 35.)], 1.3, roof);
        for (x, y) in [(61., 15.), (70., 10.)] {
            self.line(
                &[(x - 3., y - 1.), (x, y + 1.), (x + 3., y - 1.8)],
                1.15,
                tint(p.ink, 184),
            );
        }
    }

    fn clouds(&self) {
        let p = &self.colors;
        self.dot((85., 30.), 22., tint(p.detail, 80));
        // The overlapping lobes are two continuous scrolls with turned ends.
        let scroll = |x: f32, y: f32, s: f32, color| {
            let at = |(u, v): Point| (x + s * u, y + s * v);
            let mut path = vec![at((-43., 11.)), at((16., 11.))];
            let mut arc = |center, r, start: f32, end: f32| {
                path.extend((1..=14).map(|i| {
                    let t = start + (end - start) * i as f32 / 14.;
                    at(polar(center, PI * t, r))
                }));
            };
            arc((16., 3.), 8., 0.5, -0.72);
            arc((0., -1.), 11., 0., -1.);
            arc((-16., 0.), 5., 0., -1.5);
            arc((-16., 2.), 3., 0.5, -0.5);
            self.line(&path, 2.1 * s, color);
            let inner: [_; 21] = std::array::from_fn(|i| {
                let t = i as f32 / 20.;
                at(polar((0., -1.), PI * (0.5 - 1.7 * t), 7.5 - 5.3 * t))
            });
            self.line(&inner, 1.65 * s, color);
            self.line(&[at((-29., 6.5)), at((0., 6.5))], 1.65 * s, color);
            self.line(&[at((8., 6.5)), at((17., 6.5))], 1.65 * s, color);
        };
        scroll(47., 17., 0.72, tint(p.accent, 155));
        scroll(87., 34., 1.18, tint(p.accent, 247));
        scroll(61., 59., 0.72, tint(p.detail, 237));
        self.star((106., 12.), 4.6, tint(p.detail, 255));
        self.star((31., 49.), 2.9, tint(p.accent, 203));
    }

    fn seal(&self) {
        let p = &self.colors;
        // Rotated square with four inward-facing thunder frets in relief.
        let at = |u: f32, v: f32| (77. + u + v * 0.11, 36. + v - u * 0.11);
        self.oval((43., 37.), 14., 23., tint(p.accent, 34));
        self.oval((43., 37.), 12., 21., tint(p.soft, 255));
        for y in [30., 44.] {
            self.line(
                &[
                    (43., y - 7.),
                    (50., y),
                    (43., y + 7.),
                    (36., y),
                    (43., y - 7.),
                ],
                1.9,
                tint(p.accent, 75),
            );
            self.dot((43., y), 2.1, tint(p.accent, 81));
        }
        self.fill(
            &[at(-24., -24.), at(23., -24.), at(24., 23.), at(-24., 24.)],
            tint(p.accent, 252),
        );
        let paper = tint(p.on_accent, 243);
        self.line(
            &[
                at(-20., -20.),
                at(20., -20.),
                at(20., 20.),
                at(-20., 20.),
                at(-20., -20.),
            ],
            1.45,
            paper,
        );
        for (dx, dy) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)] {
            let q = |u: f32, v: f32| at(dx * u, dy * v);
            self.line(
                &[
                    q(2., 2.),
                    q(16., 2.),
                    q(16., 16.),
                    q(3., 16.),
                    q(3., 7.),
                    q(11., 7.),
                    q(11., 11.),
                    q(8., 11.),
                ],
                2.45,
                paper,
            );
        }
        for (x, y, r) in [
            (-16., -23., 1.4),
            (23., 7., 1.5),
            (-24., 12., 1.),
            (6., 23., 1.6),
            (19., -13., 0.9),
        ] {
            self.dot(at(x, y), r, tint(p.soft, 229));
        }
    }

    fn weave(&self) {
        let p = &self.colors;
        // A diagonal lattice with alternating hollow diamonds and silk flowers.
        for row in 0..5 {
            let y = 6. + row as f32 * 15.;
            for col in 0..3 {
                let x = 33. + col as f32 * 36. + (row % 2) as f32 * 18.;
                let opacity = [78, 171, 222][col];
                let frame = tint(p.accent, opacity);
                let thread = tint(p.detail, opacity);
                self.line(
                    &[
                        (x - 17., y),
                        (x, y - 14.),
                        (x + 17., y),
                        (x, y + 14.),
                        (x - 17., y),
                    ],
                    1.05,
                    frame,
                );
                if row % 2 == 0 {
                    self.fill(
                        &[(x - 12., y), (x, y - 10.), (x + 12., y), (x, y + 10.)],
                        frame,
                    );
                    self.line(
                        &[
                            (x - 6., y),
                            (x, y - 5.),
                            (x + 6., y),
                            (x, y + 5.),
                            (x - 6., y),
                        ],
                        1.4,
                        tint(p.on_accent, 180),
                    );
                } else {
                    for angle in [0., 0.5 * PI, PI, 1.5 * PI] {
                        self.leaf((x, y), polar((x, y), angle, 10.), 3.3, frame);
                    }
                }
                self.dot((x, y), 2.2, thread);
            }
        }
    }

    fn lotus(&self) {
        let p = &self.colors;
        for (x, y, w) in [
            (56., 67., 22.),
            (85., 61., 26.),
            (19., 56., 19.),
            (49., 52., 11.),
        ] {
            self.line(&[(x, y), (x + w, y)], 1.4, tint(p.muted, 128));
        }
        self.line(
            &[(45., 61.), (40., 47.), (38., 33.)],
            1.45,
            tint(p.accent, 198),
        );
        self.line(
            &[(69., 63.), (72., 53.), (73., 46.)],
            2.05,
            tint(p.accent, 247),
        );
        for (x, y, s) in [(104., 50., 1.), (47., 61., 0.7)] {
            self.oval((x, y), 24. * s, 8. * s, tint(p.accent, 196));
            self.fill(
                &[(x, y), (x + 12. * s, y - 9. * s), (x + 24. * s, y - 4. * s)],
                tint(p.soft, 255),
            );
            self.dot((x - 10. * s, y), 1.9 * s, tint(p.paper, 220));
        }
        self.leaf((38., 36.), (34., 19.), 5.1, tint(p.detail, 235));
        self.leaf((38., 36.), (29., 25.), 3.7, tint(p.accent, 213));
        self.leaf((38., 36.), (41., 27.), 3., tint(p.accent, 197));
        for (x, y, width, amount) in [
            (55., 18., 8., 0.48),
            (91., 18., 8., 0.48),
            (73., 7., 11., 0.66),
            (45., 28., 8.7, 0.8),
            (101., 28., 8.7, 0.8),
            (62., 22., 7.9, 0.95),
            (84., 22., 7.9, 0.95),
            (48., 43., 6.6, 0.74),
            (98., 43., 6.6, 0.74),
            (73., 27., 8., 1.),
        ] {
            let color = tint(p.paper, 255).lerp_to_gamma(tint(p.detail, 255), amount);
            self.leaf((73., 49.), (x, y), width, color);
            self.line(&[(73., 48.), (x, y)], 0.86, tint(p.on_accent, 95));
        }
        for (x, y) in [(69., 42.), (73., 40.), (77., 42.)] {
            self.dot((x, y), 1.45, tint(p.on_accent, 249));
        }
    }

    fn snow(&self) {
        let p = &self.colors;
        let (pine, powder, shadow) = if tint(p.paper, 255).r() < 128 {
            (p.detail, p.ink, p.paper)
        } else {
            (p.accent, p.paper, p.ink)
        };
        self.ridge(
            &[(0., 73.), (8., 60.), (41., 43.), (72., 51.), (121., 27.)],
            73.,
            tint(p.accent, 76),
            tint(p.accent, 5),
        );
        for (x, y, s) in [(50., 53., 0.59), (108., 51., 0.77), (78., 61., 1.1)] {
            let at = |u: f32, v: f32| (x + u * s, y + v * s);
            self.line(&[at(0., -29.), (x, y)], 2.6 * s, tint(shadow, 204));
            for (top, w) in [(-31., 17.), (-39., 13.), (-48., 9.)] {
                let base = top + w + 8.;
                self.fill(
                    &[at(0., top), at(-w, base), at(0., base + 2.), at(w, base)],
                    tint(pine, 246),
                );
                self.line(
                    &[
                        at(-w, base - 1.),
                        at(-w * 0.5, base - 3.),
                        at(0., base - 1.),
                        at(w * 0.55, base - 4.),
                        at(w, base - 1.),
                    ],
                    2.35 * s,
                    tint(shadow, 166),
                );
                self.fill(
                    &[
                        at(0., top - 1.),
                        at(-w * 0.68, base - 6.),
                        at(0., base - 5.),
                        at(w * 0.69, base - 8.),
                    ],
                    tint(powder, 240),
                );
            }
        }
        self.ridge(
            &[
                (0., 73.),
                (10., 69.),
                (51., 51.),
                (82., 60.),
                (101., 59.),
                (122., 52.),
            ],
            73.,
            tint(powder, 197),
            tint(powder, 36),
        );
        for (x, y, r) in [
            (31., 24., 4.8),
            (60., 13., 2.3),
            (91., 21., 3.3),
            (108., 9., 2.6),
        ] {
            self.star((x, y), r, tint(p.detail, 255));
        }
        for pt in [
            (21., 37.),
            (41., 13.),
            (48., 22.),
            (58., 26.),
            (99., 11.),
            (28., 11.),
            (32., 47.),
        ] {
            self.dot(pt, 1.45, tint(p.accent, 141));
        }
    }

    fn ginkgo(&self) {
        let p = &self.colors;
        for (base, angle, length, rgb) in [
            ((43., 46.), -2.38, 20., p.accent),
            ((94., 51.), -0.62, 27., p.detail),
            ((76., 42.), -1.82, 34., p.accent),
        ] {
            let tip = |t: f32| {
                let notch = 0.21 * (1. - t.abs() * 7.).max(0.);
                let radius = length * (1. - notch - 0.2 * t * t + 0.024 * (t * 22.).sin());
                polar(base, angle + t * 0.93, radius)
            };
            let stem = polar(base, angle + PI, length * 0.51);
            self.line(&[stem, base], 1.5, tint(rgb, 219));
            self.wash(
                (0..=40).map(|i| (tip(i as f32 / 20. - 1.), base)),
                tint(rgb, 244),
                tint(rgb, 116),
            );
            for t in [-0.8, -0.58, -0.33, -0.12, 0.17, 0.42, 0.67, 0.86] {
                self.line(&[base, tip(t)], 0.85, tint(p.paper, 137));
            }
        }
        self.leaf((35., 57.), (23., 62.), 3.1, tint(p.detail, 222));
        self.leaf((109., 15.), (101., 21.), 2.6, tint(p.accent, 190));
    }
}
