//! Colours that carry meaning in the list: priority and Status.
//!
//! The Status names are those of SUSE Bugzilla (see the TDD). A Status this
//! module does not know, for example one of another Bug Tracker, is shown
//! without colour.

use ratatui::style::{Color, Modifier, Style};

/// The colour of a priority such as `P2` or `P2 - High`: red for `P1`, then
/// orange, yellow and grey down to `P5`. Anything else gets no colour.
pub(super) fn priority_style(priority: &str) -> Style {
    let level = priority.split(" - ").next().unwrap_or(priority).trim();
    match level.to_ascii_uppercase().as_str() {
        "P1" => Style::new().fg(Color::Red).add_modifier(Modifier::BOLD),
        "P2" => Style::new().fg(Color::Rgb(0xE6, 0x7E, 0x22)),
        "P3" => Style::new().fg(Color::Yellow),
        "P4" => Style::new().fg(Color::Gray),
        "P5" => Style::new().fg(Color::DarkGray),
        _ => Style::new(),
    }
}

/// A light background with dark text for a known Status, `None` otherwise.
pub(super) fn status_style(status: &str) -> Option<Style> {
    let background = match status.to_ascii_uppercase().as_str() {
        "NEW" => Color::Rgb(0xA6, 0xC8, 0xFF),
        "CONFIRMED" => Color::Rgb(0xD2, 0xB8, 0xF0),
        "IN_PROGRESS" => Color::Rgb(0xF5, 0xE0, 0x8A),
        "RESOLVED" => Color::Rgb(0xA8, 0xE0, 0xB4),
        "REOPENED" => Color::Rgb(0xF5, 0xA8, 0xA8),
        "NEEDINFO" => Color::Rgb(0xF5, 0xC8, 0x9A),
        "VERIFIED" => Color::Rgb(0x9A, 0xE0, 0xD8),
        _ => return None,
    };
    Some(Style::new().bg(background).fg(Color::Black))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn priorities_fade_from_red_to_grey() {
        let fg = |p| priority_style(p).fg;
        assert_eq!(fg("P1"), Some(Color::Red));
        assert_eq!(fg("P5"), Some(Color::DarkGray));
        let levels = ["P1", "P2", "P3", "P4", "P5"];
        let colours: Vec<_> = levels.iter().map(|p| fg(p)).collect();
        assert!(colours.iter().all(Option::is_some));
        // Five different colours: no two levels look alike.
        for (i, a) in colours.iter().enumerate() {
            assert!(colours[i + 1..].iter().all(|b| a != b), "{levels:?}");
        }
    }

    #[test]
    fn a_full_priority_name_is_read_like_its_level() {
        assert_eq!(priority_style("P1 - Urgent"), priority_style("P1"));
        assert_eq!(priority_style("p3 - Medium"), priority_style("P3"));
    }

    #[test]
    fn unknown_priorities_are_not_coloured() {
        for p in ["", "High", "P6", "P"] {
            assert_eq!(priority_style(p), Style::new(), "{p:?}");
        }
    }

    #[test]
    fn every_bugzilla_status_has_its_own_light_background() {
        let names = ["NEW", "CONFIRMED", "IN_PROGRESS", "RESOLVED", "REOPENED"];
        let styles: Vec<_> =
            names.iter().map(|n| status_style(n).unwrap().bg).collect();
        for (i, a) in styles.iter().enumerate() {
            assert!(a.is_some());
            assert!(styles[i + 1..].iter().all(|b| a != b), "{names:?}");
        }
        // Dark text on a light background.
        assert_eq!(status_style("NEW").unwrap().fg, Some(Color::Black));
    }

    #[test]
    fn status_names_ignore_case_and_unknown_ones_have_no_colour() {
        assert_eq!(status_style("resolved"), status_style("RESOLVED"));
        assert_eq!(status_style("SOMETHING_ELSE"), None);
        assert_eq!(status_style(""), None);
    }
}
