//! The "Ready to play?" readiness confirm (Story 6.3, FR-24, UX-DR42): the
//! checklist dialog shown through the shared `Modals` host before every
//! Play unless "Don't ask again" was ticked (`skip_ready_confirm` in
//! `settings.toml`). Play is the primary (initial focus, Enter), Cancel the
//! ghost secondary, Esc cancels (and is STOP, Story 4.7). The checkbox
//! "Don't ask again" sits on the left of the action row.
//!
//! Each confirm request has a sequence number (E5-A4): the dialog's id is
//! derived from it ([`dialog_id`]) and the app reads only the outcome of
//! the pending request's id. The `confirm` log lines are built here.

use egui::Id;

use super::modal::{ModalAction, ModalBody, ModalOutcome, ModalSpec};
use crate::play::{PlayFrom, PlayTrigger};

/// The dialog title (`EXPERIENCE.md` Microcopy).
pub const TITLE: &str = "Ready to play?";
/// The checklist rows (U+2019 apostrophes, as the mock).
pub const ROWS: [&str; 3] = [
    "The ocarina is out in free play.",
    "Don\u{2019}t touch the controller until the song ends.",
    "Don\u{2019}t dock the Switch.",
];
/// The checkbox label.
pub const DONT_ASK: &str = "Don\u{2019}t ask again";
/// The primary button.
pub const PLAY: &str = "Play";
/// The secondary button.
pub const CANCEL: &str = "Cancel";

/// Every fixed string of the dialog (the banned-words check).
pub const COPY: [&str; 7] = [TITLE, ROWS[0], ROWS[1], ROWS[2], DONT_ASK, PLAY, CANCEL];

/// The id source of the confirm request `seq`.
fn id_source(seq: u64) -> (&'static str, u64) {
    ("readiness-confirm", seq)
}

/// The readiness dialog of the confirm request `seq`.
#[must_use]
pub fn readiness_dialog(seq: u64) -> ModalSpec {
    ModalSpec::new(
        id_source(seq),
        TITLE,
        ModalBody::Checklist(ROWS.iter().map(|r| (*r).to_owned()).collect()),
        ModalAction::new(PLAY),
    )
    .with_secondary(ModalAction::new(CANCEL))
    .with_checkbox(DONT_ASK)
}

/// The dialog id of the confirm request `seq`, for
/// `Modals::take_outcome_checked`.
#[must_use]
pub fn dialog_id(seq: u64) -> Id {
    Id::unique(id_source(seq))
}

/// How the owner answered (the `answer=` value).
#[must_use]
pub const fn answer(outcome: ModalOutcome) -> &'static str {
    match outcome {
        ModalOutcome::Primary => "play",
        ModalOutcome::Secondary => "cancel",
        ModalOutcome::Dismissed => "esc",
    }
}

/// `shown seq=<n> from=<cursor|start> trigger=<button|shortcut>`.
#[must_use]
pub fn shown_line(seq: u64, from: PlayFrom, trigger: PlayTrigger) -> String {
    format!(
        "shown seq={seq} from={} trigger={}",
        from.as_str(),
        trigger.as_str()
    )
}

/// `answered seq=<n> answer=<play|cancel|esc> dont_ask=<bool>`.
#[must_use]
pub fn answered_line(seq: u64, outcome: ModalOutcome, dont_ask: bool) -> String {
    format!(
        "answered seq={seq} answer={} dont_ask={dont_ask}",
        answer(outcome)
    )
}

/// `skipped from=<f> trigger=<t>`.
#[must_use]
pub fn skipped_line(from: PlayFrom, trigger: PlayTrigger) -> String {
    format!(
        "skipped from={} trigger={}",
        from.as_str(),
        trigger.as_str()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_and_ids() {
        let s = readiness_dialog(7);
        assert_eq!(s.title, "Ready to play?");
        assert_eq!(s.primary, ModalAction::new("Play"));
        assert_eq!(s.secondary, Some(ModalAction::new("Cancel")));
        assert_eq!(s.checkbox.as_deref(), Some("Don\u{2019}t ask again"));
        assert!(s.opening_esc_dismisses);
        assert_eq!(s.id, dialog_id(7));
        assert_ne!(dialog_id(7), dialog_id(8));
    }

    #[test]
    fn lines() {
        assert_eq!(
            shown_line(3, PlayFrom::Start, PlayTrigger::Button),
            "shown seq=3 from=start trigger=button"
        );
        assert_eq!(
            answered_line(3, ModalOutcome::Dismissed, false),
            "answered seq=3 answer=esc dont_ask=false"
        );
        assert_eq!(
            skipped_line(PlayFrom::Cursor, PlayTrigger::Shortcut),
            "skipped from=cursor trigger=shortcut"
        );
    }
}
