//! Letters made of single strokes, as a shop prints them on a board.
use super::super::{P, Text};
use super::shape::{add, turned};

/// Each letter's strokes as pairs of digits, x then y, on a grid where the
/// foot of the letters is at 2, capitals reach 8 and tails go down to 0.
#[rustfmt::skip]
const LETTERS: [&str; 95] = [
    "",                                              // space
    "0804 0302",                                     // !
    "0806 2826",                                     // "
    "1812 3832 0646 0444",                           // #
    "473818070615354443321203 2921",                 // $
    "0248 0818170708 3343423233",                    // %
    "42071828370403122244",                          // &
    "0806",                                          // '
    "28171322",                                      // (
    "08171302",                                      // )
    "2723 0644 0446",                                // *
    "2723 0545",                                     // +
    "1301",                                          // ,
    "0535",                                          // -
    "0302",                                          // .
    "0248",                                          // /
    "183847433212030718",                            // 0
    "172822 1232",                                   // 1
    "07183847460242",                                // 2
    "0718384746354443321203 1535",                   // 3
    "32380444",                                      // 4
    "480805354443321203",                            // 5
    "3818070312324344351504",                        // 6
    "084812",                                        // 7
    "15060718384746351504031232434435",              // 8
    "4635150607183847433212",                        // 9
    "0302 0605",                                     // :
    "1301 1615",                                     // ;
    "470543",                                        // <
    "0444 0646",                                     // =
    "074503",                                        // >
    "0718384746352524 2322",                         // ?
    "36261514243536 3534454738180703123242",         // @
    "0206284642 0444",                               // A
    "02083847463505 3544433202",                     // B
    "4738180703123243",                              // C
    "02082846442202",                                // D
    "48080242 0535",                                 // E
    "480802 0535",                                   // F
    "47381807031232434525",                          // G
    "0208 4248 0545",                                // H
    "1218 0828 0222",                                // I
    "4843321203",                                    // J
    "0208 4804 1542",                                // K
    "080242",                                        // L
    "0208254842",                                    // M
    "02084248",                                      // N
    "183847433212030718",                            // O
    "02083847463505",                                // P
    "183847433212030718 2442",                       // Q
    "02083847463505 2542",                           // R
    "473818070615354443321203",                      // S
    "0848 2822",                                     // T
    "080312324348",                                  // U
    "082248",                                        // V
    "0812253248",                                    // W
    "0248 0842",                                     // X
    "082548 2522",                                   // Y
    "08480242",                                      // Z
    "28080222",                                      // [
    "0842",                                          // backslash
    "08282202",                                      // ]
    "062846",                                        // ^
    "0141",                                          // _
    "0817",                                          // `
    "3526160503122233 3632",                         // a
    "0208 0516263533221203",                         // b
    "3526160503122233",                              // c
    "3238 3526160503122233",                         // d
    "04343526160503122233",                          // e
    "281712 0626",                                   // f
    "3631201001 3526160503122233",                   // g
    "0208 0516263532",                               // h
    "0206 0807",                                     // i
    "161100 1817",                                   // j
    "0208 3603 1432",                                // k
    "0802",                                          // l
    "0206 05162522 25364542",                        // m
    "0206 0516263532",                               // n
    "162635332212030516",                            // o
    "0006 0516263533221203",                         // p
    "3630 3526160503122233",                         // q
    "0206 051626",                                   // r
    "3616051424332202",                              // s
    "18132232 0626",                                 // t
    "0603122233 3632",                               // u
    "062246",                                        // v
    "0612243246",                                    // w
    "0236 0632",                                     // x
    "0622 4610",                                     // y
    "06360232",                                      // z
    "28171605141322",                                // {
    "0801",                                          // |
    "08171625141302",                                // }
    "05163445",                                      // ~
];

fn strokes(c: char) -> Vec<Vec<P>> {
    let said = match (c, u32::from(c).checked_sub(32)) {
        (_, Some(i)) if i < 95 => LETTERS[i as usize],
        // The two ways to write micro and ohm.
        ('\u{b5}' | '\u{3bc}', _) => "0006 0603122233 3632",
        ('\u{2126}' | '\u{3a9}', _) => "021214050718384745343242",
        ('\u{b0}', _) => "0806262808",
        ('\u{b1}', _) => "2824 0646 0242",
        // A box, so a letter that cannot be printed is seen and not lost.
        _ => "0208484202",
    };
    let digits = |s: &str| -> Vec<f64> { s.bytes().map(|b| f64::from(b - b'0')).collect() };
    said.split_whitespace()
        .map(|s| {
            let d = digits(s);
            d.chunks_exact(2).map(|p| [p[0], p[1] - 2.0]).collect()
        })
        .collect()
}

/// How wide the line is for letters of a height: never thinner than what most
/// shops print.
pub fn width(height: f64) -> f64 {
    (height * 0.15).max(0.15)
}

/// The lines of a text on the board. `at` is its middle, `height` that of a capital.
pub fn lines(t: &Text) -> Vec<Vec<P>> {
    let k = t.height / 6.0;
    let (mut x, mut all) = (0.0, Vec::new());
    for c in t.text.chars() {
        if c == ' ' {
            x += 4.0;
            continue;
        }
        let s = strokes(c);
        let wide = s.iter().flatten().fold(0.0, |w: f64, p| w.max(p[0]));
        all.extend(
            s.into_iter()
                .map(|l| l.into_iter().map(|p| [p[0] + x, p[1]]).collect::<Vec<P>>()),
        );
        x += wide + 1.8;
    }
    let mid = (x - 1.8).max(0.0) / 2.0;
    for p in all.iter_mut().flatten() {
        let q = [(p[0] - mid) * k, (p[1] - 3.0) * k];
        *p = add(
            turned([if t.back { -q[0] } else { q[0] }, q[1]], t.turn),
            t.at,
        );
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_stand_at_their_middle_with_the_height_asked_for() {
        let mut t = Text {
            text: "H1".into(),
            at: [10.0, 5.0],
            height: 1.2,
            ..Default::default()
        };
        let (lo, hi) = super::super::shape::bounds(lines(&t).iter().flatten()).unwrap();
        assert!((hi[1] - lo[1] - 1.2).abs() < 1e-9);
        assert!(((hi[1] + lo[1]) / 2.0 - 5.0).abs() < 1e-9 && lo[0] < 10.0 && hi[0] > 10.0);
        // On the back it reads the other way round.
        let front = lines(&t)[0][0][0] - 10.0;
        t.back = true;
        assert!((lines(&t)[0][0][0] - 10.0 + front).abs() < 1e-9);
        for s in LETTERS.iter().flat_map(|l| l.split(' ')) {
            assert!(
                s.len() % 2 == 0 && s.bytes().all(|b| b.is_ascii_digit()),
                "{s}"
            );
        }
    }
}
