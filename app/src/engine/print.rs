//! The words on the screen in reading order, each line with the point to press: what
//! `observe` gives a model that takes no pictures, or an app that names no controls.

/// A line of text and its box: x0, y0, x1, y1.
pub type Line = (String, [f64; 4]);

/// More lines than this are cut: a full screen of code has fewer.
const MOST: usize = 300;
/// With fewer named controls than this a window tells next to nothing about itself.
const FEW: usize = 5;
/// An empty strip at least this part of the window's width parts a side list from the rest.
const GAP: f64 = 0.012;

/// Is the list of controls too poor to work from: a canvas, a game, a drawing?
pub fn bare<'a>(titles: impl Iterator<Item = &'a str>) -> bool {
    titles.filter(|t| !t.trim().is_empty()).count() < FEW
}

fn middle(b: &[f64; 4]) -> (f64, f64) {
    ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0)
}

/// Several languages have read the same picture: of the readings of one place the one with the
/// fewest odd words stays, the earlier one when they are equal.
#[cfg(any(windows, test))]
pub fn one_reading(lines: Vec<Line>) -> Vec<Line> {
    let over = |a: &[f64; 4], b: &[f64; 4]| {
        let (w, h) = (a[2].min(b[2]) - a[0].max(b[0]), a[3].min(b[3]) - a[1].max(b[1]));
        let size = |r: &[f64; 4]| (r[2] - r[0]) * (r[3] - r[1]);
        w > 0.0 && h > 0.0 && w * h > 0.5 * size(a).min(size(b))
    };
    let mut ranked: Vec<(usize, Line)> = lines.into_iter().map(|l| (odd(&l.0), l)).collect();
    ranked.sort_by_key(|(n, _)| *n);
    let mut out: Vec<Line> = Vec::new();
    for (_, l) in ranked {
        if !out.iter().any(|o| over(&o.1, &l.1)) {
            out.push(l);
        }
    }
    out
}

/// Words no language has: two alphabets in one, a capital or a digit after a small letter.
#[cfg(any(windows, test))]
fn odd(text: &str) -> usize {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| {
            let letters = || w.chars().filter(|c| c.is_alphabetic());
            let c: Vec<char> = w.chars().collect();
            letters().any(|c| c.is_ascii()) && letters().any(|c| c as u32 >= 0x370)
                || c.windows(2).any(|p| p[0].is_lowercase() && (p[1].is_uppercase() || p[1].is_ascii_digit()))
        })
        .count()
}

/// `X,Y words`, as a step takes the point; the window in front first and, after a line that
/// says so, what is around it. True: some lines were cut.
pub fn told(lines: Vec<Line>, window: Option<[f64; 4]>) -> (Vec<String>, bool) {
    let inside = |b: &[f64; 4]| {
        let (x, y) = middle(b);
        window.is_none_or(|w| w[0] <= x && x <= w[2] && w[1] <= y && y <= w[3])
    };
    let (own, around): (Vec<Line>, Vec<Line>) = lines.into_iter().filter(|(t, _)| !t.trim().is_empty()).partition(|(_, b)| inside(b));
    let say = |(t, b): &Line| {
        let (x, y) = middle(b);
        format!("{},{} {}", x.round(), y.round(), t.split_whitespace().collect::<Vec<_>>().join(" "))
    };
    let mut out = Vec::new();
    let mut parts = panes(own);
    let several = parts.len() > 1;
    for p in &mut parts {
        if several {
            let (from, to) = p.iter().fold((f64::MAX, f64::MIN), |a, (_, b)| (a.0.min(b[0]), a.1.max(b[2])));
            out.push(format!("-- x {} to {} --", from.round(), to.round()));
        }
        out.extend(rows(std::mem::take(p)).iter().map(say));
    }
    if !around.is_empty() {
        out.push("-- outside the window in front --".into());
        out.extend(rows(around).iter().map(say));
    }
    let more = out.len() > MOST;
    out.truncate(MOST);
    (out, more)
}

/// A list at the side and the main part are read one after the other: they part at the first
/// empty strip that no line crosses, with 3 lines or more in the left 45% before it. Strips
/// further right (the two sides of a conversation) part nothing.
fn panes(mut lines: Vec<Line>) -> Vec<Vec<Line>> {
    lines.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
    let Some(from) = lines.first().map(|l| l.1[0]) else { return Vec::new() };
    let wide = lines.iter().map(|l| l.1[2]).fold(from, f64::max) - from;
    let mut right = f64::MIN;
    for i in 0..lines.len() {
        if i >= 3 && right <= from + 0.45 * wide && lines[i].1[0] >= right + GAP * wide {
            let rest = lines.split_off(i);
            return vec![lines, rest];
        }
        right = right.max(lines[i].1[2]);
    }
    vec![lines]
}

/// Top to bottom, and left to right within a row: a line belongs to the row whose first line
/// has its middle beside it, so words a pixel higher or lower do not change places.
fn rows(mut lines: Vec<Line>) -> Vec<Line> {
    lines.sort_by(|a, b| middle(&a.1).1.total_cmp(&middle(&b.1).1));
    let mut out: Vec<Line> = Vec::with_capacity(lines.len());
    let mut row = 0;
    for l in lines {
        let same = out.get(row).is_some_and(|(_, r)| {
            let near = (r[3] - r[1]).min(l.1[3] - l.1[1]) / 2.0;
            (middle(r).1 - middle(&l.1).1).abs() < near
        });
        if !same {
            row = out.len();
        }
        let at = out[row..].iter().position(|o| o.1[0] > l.1[0]).map_or(out.len(), |i| row + i);
        out.insert(at, l);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(t: &str, x: f64, y: f64, w: f64) -> Line {
        (t.into(), [x, y, x + w, y + 10.0])
    }

    #[test]
    fn a_row_reads_from_left_to_right() {
        let (out, more) = told(vec![at("right", 100.0, 10.0, 40.0), at("left", 0.0, 12.0, 20.0), at("below", 0.0, 60.0, 20.0)], None);
        assert_eq!(out, ["10,17 left", "120,15 right", "10,65 below"]);
        assert!(!more);
        // however many stand in one row, a pixel up or down each
        let row = [("a", 11.0), ("b", 13.0), ("c", 10.0), ("d", 12.0)];
        let (out, _) = told(row.iter().enumerate().rev().map(|(i, (t, y))| at(t, i as f64 * 50.0, *y, 10.0)).collect(), None);
        assert_eq!(out.iter().map(|l| l.split(' ').nth(1).unwrap()).collect::<String>(), "abcd");
    }

    #[test]
    fn a_list_beside_a_conversation_is_read_first() {
        let lines = vec![
            at("chat A", 20.0, 10.0, 60.0), at("chat B", 20.0, 50.0, 60.0), at("chat C", 20.0, 90.0, 60.0),
            at("hi", 320.0, 20.0, 60.0), at("12:00", 600.0, 40.0, 60.0), at("hello back", 880.0, 60.0, 100.0), at("bye", 320.0, 80.0, 60.0),
        ];
        assert_eq!(told(lines, None).0, [
            "-- x 20 to 80 --", "50,15 chat A", "50,55 chat B", "50,95 chat C",
            "-- x 320 to 980 --", "350,25 hi", "630,45 12:00", "930,65 hello back", "350,85 bye",
        ]);
    }

    #[test]
    fn the_window_in_front_comes_first() {
        let (out, _) = told(vec![at("Clock", 5.0, 0.0, 20.0), at("  Save   as ", 110.0, 110.0, 20.0), at(" ", 120.0, 150.0, 5.0)], Some([100.0, 100.0, 300.0, 300.0]));
        assert_eq!(out, ["120,115 Save as", "-- outside the window in front --", "15,5 Clock"]);
        assert_eq!(told(Vec::new(), None), (Vec::new(), false));
    }

    #[test]
    fn a_long_text_is_cut_and_says_so() {
        let (out, more) = told((0..400).map(|i| at("x", 0.0, i as f64 * 20.0, 10.0)).collect(), None);
        assert!(more && out.len() == MOST);
    }

    #[test]
    fn of_two_readings_of_a_place_one_stays() {
        let b = [0.0, 0.0, 100.0, 10.0];
        let lines = vec![("CoxpaHHTb".into(), b), ("Next".into(), [0.0, 40.0, 40.0, 50.0]), ("\u{421}\u{43e}\u{445}".into(), [2.0, 0.0, 98.0, 11.0])];
        assert_eq!(one_reading(lines).iter().map(|l| l.0.as_str()).collect::<Vec<_>>(), ["Next", "\u{421}\u{43e}\u{445}"]);
    }

    #[test]
    fn a_window_with_a_few_names_is_bare() {
        assert!(bare(["Close", "", " ", "Zoom"].into_iter()));
        assert!(!bare(["Close", "Zoom", "Save", "Open", "Print"].into_iter()));
    }
}
