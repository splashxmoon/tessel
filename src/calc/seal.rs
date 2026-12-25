//! An O-ring in its groove.
use super::{Answer, In, Sum, num, pick};
use std::f64::consts::PI;

pub const ORING: Sum = Sum {
    id: "oring",
    title: "O-ring",
    about: "Whether a groove squeezes an O-ring enough to seal, and leaves it room.",
    fields: &[
        pick(
            "seals",
            "How it seals",
            "still",
            &[
                ("still", "Round a shaft or in a bore, standing still"),
                ("moving", "Round a rod or piston that slides"),
                ("face", "Under a lid"),
            ],
        ),
        num("cord", "Cord", "mm", 2.62, 0.5, 20.0),
        num("spread", "Cord, more or less", "mm", 0.08, 0.0, 1.0),
        num("inside", "Ring, inside", "mm", 20.0, 0.5, 5000.0),
        num(
            "groove",
            "Groove, where the ring sits on it",
            "mm",
            20.5,
            0.5,
            5000.0,
        )
        .hint("The diameter at the bottom of the groove round a shaft."),
        num("deep", "Depth for the ring", "mm", 2.08, 0.1, 30.0)
            .hint("From the bottom of the groove to the face it seals on, with any gap."),
        num("deep_spread", "Depth, more or less", "mm", 0.03, 0.0, 1.0),
        num("wide", "Width of the groove", "mm", 3.6, 0.1, 60.0),
    ],
    formulas: &[
        "Squeeze = (cord − depth) / cord, at both ends of the tolerances",
        "Stretch = (groove − inside) / inside",
        "Fill = π cord² / 4 / (depth × width)",
    ],
    sources: &["Parker O-Ring Handbook, ORD 5700, section 4 and Design Chart 4-2"],
    run: oring,
};

fn oring(a: &In) -> Result<Answer, String> {
    let (w, dw) = (a.n("cord"), a.n("spread"));
    let (h, dh, wide) = (a.n("deep"), a.n("deep_spread"), a.n("wide"));
    if dw >= w || dh >= h {
        return Err("A tolerance is as large as the size itself.".into());
    }
    let least = (w - dw - h - dh) / (w - dw) * 100.0;
    let most = (w + dw - h + dh) / (w + dw) * 100.0;
    // Below the first it may leak, above the second it is hard to fit or wears.
    let (low, high) = match a.w("seals") {
        "moving" => (8.0, 20.0),
        "face" => (15.0, 32.0),
        _ => (12.0, 32.0),
    };
    let mut r = Answer::default();
    r.judge(
        "squeeze_least",
        "Squeeze, at least",
        "%",
        least,
        if least <= 0.0 {
            "bad"
        } else if least < low {
            "warn"
        } else {
            "good"
        },
    );
    r.judge(
        "squeeze_most",
        "Squeeze, at most",
        "%",
        most,
        if most > high { "warn" } else { "good" },
    );
    let area = |d: f64| PI / 4.0 * d * d;
    let fill = area(w + dw) / ((h - dh) * wide) * 100.0;
    r.judge(
        "fill",
        "Groove filled, at most",
        "%",
        fill,
        if fill > 100.0 {
            "bad"
        } else if fill > 85.0 {
            "warn"
        } else {
            "good"
        },
    );
    if a.w("seals") != "face" {
        let inside = a.n("inside");
        let stretch = (a.n("groove") - inside) / inside * 100.0;
        r.judge(
            "stretch",
            "Stretch",
            "%",
            stretch,
            if stretch > 5.0 || stretch < 0.0 {
                "warn"
            } else {
                "good"
            },
        );
        if stretch > 5.0 {
            r.note("Stretched by more than 5 % a ring ages fast, and its cord gets thinner.");
        }
        if stretch < 0.0 {
            r.note("The ring is larger than its groove, so it hangs loose and may be pinched as it goes in.");
        }
    }
    if least <= 0.0 {
        r.note("With both at the wrong end of their tolerances nothing touches: it leaks.");
    }
    if fill > 85.0 {
        r.note("Rubber swells and grows as it warms, and it cannot be pressed smaller. Leave 15 % of the groove empty.");
    }
    r.note("The gap it is pushed towards must be small as well: at high pressure the ring creeps into it. That is not checked.");
    Ok(r)
}
