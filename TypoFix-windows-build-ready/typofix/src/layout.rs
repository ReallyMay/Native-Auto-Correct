//! Display-independent popup placement logic, tested without requiring Windows.
pub fn place_popup(anchor: (i32, i32, i32, i32), work: (i32, i32, i32, i32),
                   wanted_width: i32, wanted_height: i32, gap: i32) -> (i32, i32, i32, i32) {
    place_popup_at(anchor, work, wanted_width, wanted_height, gap, 0)
}

/// Preference: 0 = automatic, 1 = above the caret, 2 = below the caret.
pub fn place_popup_at(anchor: (i32, i32, i32, i32), work: (i32, i32, i32, i32),
                      wanted_width: i32, wanted_height: i32, gap: i32, preference: u8) -> (i32, i32, i32, i32) {
    let (left, top, right, bottom) = work;
    let work_width = (right - left).max(1);
    let work_height = (bottom - top).max(1);
    let width = wanted_width.max(1).min(work_width);
    let height = wanted_height.max(1).min(work_height);
    let x = anchor.0.min(right - width).max(left);
    let above = anchor.1 - height - gap;
    let below = (anchor.3 + gap).min(bottom - height).max(top);
    let y = match preference {
        1 => above.max(top).min(bottom - height),
        2 => below,
        _ if above >= top => above,
        _ => below,
    };
    (x, y, width, height)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stays_inside_negative_origin_monitor() {
        let p = place_popup((-1600, 40, -1300, 70), (-1920, 0, 0, 1040), 500, 48, 6);
        assert!(p.0 >= -1920 && p.0 + p.2 <= 0);
        assert!(p.1 >= 0 && p.1 + p.3 <= 1040);
    }
    #[test]
    fn moves_below_when_there_is_no_room_above() {
        let p = place_popup((100, 10, 300, 30), (0, 0, 800, 600), 260, 48, 5);
        assert_eq!(p.1, 35);
    }
    #[test]
    fn clamps_oversized_popup_to_small_work_area() {
        assert_eq!(place_popup((0, 0, 10, 10), (0, 0, 320, 200), 700, 300, 4), (0, 0, 320, 200));
    }

    #[test]
    fn honors_above_and_below_preferences() {
        let work = (0, 0, 800, 600);
        let anchor = (100, 250, 300, 270);
        assert_eq!(place_popup_at(anchor, work, 260, 48, 5, 1).1, 197);
        assert_eq!(place_popup_at(anchor, work, 260, 48, 5, 2).1, 275);
    }
}
