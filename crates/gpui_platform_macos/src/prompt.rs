//! Which answers of a prompt the keys give (neiii/faim-http#1777).
//!
//! `NSAlert` gives its first button Return, unless its title is Cancel: then it gives it
//! Esc instead, and the alert has no default button. The starting focus, which Space
//! presses, was then put on the last answer that isn't a cancel, so in a prompt that
//! offers Cancel first and something destructive after it, Space destroyed.
//!
//! A prompt says nothing of which answer destroys, so the order says it: the first answer
//! is the default. Return gives it, and the starting focus is on it, so Space does too.
//! The cancel answer takes Esc, the first answer as well when it is both.

use gpui::PromptButton;
use objc2::{
    MainThreadMarker, MainThreadOnly, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool},
    sel,
};
use objc2_app_kit::{NSAlert, NSButton};
use objc2_foundation::{NSInteger, NSRect, NSString};

const RETURN: &str = "\r";
const ESCAPE: &str = "\u{1b}";

/// The answer Esc gives: the first marked as a cancel, or the one titled Cancel, which
/// `NSAlert` would give Esc by its title.
fn escape_answer(answers: &[PromptButton]) -> Option<usize> {
    answers
        .iter()
        .position(PromptButton::is_cancel)
        .or_else(|| {
            answers
                .iter()
                .position(|answer| answer.label().eq_ignore_ascii_case("cancel"))
        })
}

/// Adds a button to `alert` for each of `answers`, tagged with its place, and gives the
/// first Return and the starting focus and the cancel answer Esc.
pub(crate) fn add_answers(alert: &NSAlert, answers: &[PromptButton], marker: MainThreadMarker) {
    let escape = escape_answer(answers);
    for (ix, answer) in answers.iter().enumerate() {
        let button = alert.addButtonWithTitle(&NSString::from_str(answer.label()));
        button.setTag(ix as NSInteger);
        if ix == 0 {
            button.setKeyEquivalent(&NSString::from_str(RETURN));
            alert.window().setInitialFirstResponder(Some(&button));
            if escape == Some(ix) {
                press_on_escape(alert, &button, marker);
            }
        } else if escape == Some(ix) {
            button.setKeyEquivalent(&NSString::from_str(ESCAPE));
        }
    }
}

/// Has Esc press `button`, whose own key equivalent is Return and which can hold only one:
/// a button of no size, which nothing but the key reaches, presses it.
fn press_on_escape(alert: &NSAlert, button: &NSButton, marker: MainThreadMarker) {
    let Some(content) = alert.window().contentView() else {
        return;
    };
    let escape: Retained<NSButton> =
        NSButton::initWithFrame(NSButton::alloc(marker), NSRect::default());
    let target: &AnyObject = button;
    // SAFETY: the target is an `NSButton`, which answers `performClick:`. The alert's
    // window holds both views, so the unretained target outlives its sender.
    unsafe {
        escape.setTarget(Some(target));
        escape.setAction(Some(sel!(performClick:)));
    }
    escape.setKeyEquivalent(&NSString::from_str(ESCAPE));
    escape.setTransparent(true);
    escape.setRefusesFirstResponder(true);
    // SAFETY: every view answers `setAccessibilityElement:`, which takes a `BOOL`.
    let _: () = unsafe { msg_send![&*escape, setAccessibilityElement: Bool::NO] };
    content.addSubview(&escape);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_gives_the_cancel_answer_wherever_it_stands() {
        let ok = PromptButton::ok;
        let other = |label: &'static str| PromptButton::new(label);
        assert_eq!(
            escape_answer(&[PromptButton::cancel("Not Now"), ok("Install")]),
            Some(0)
        );
        assert_eq!(
            escape_answer(&[
                ok("Save"),
                other("Don't Save"),
                PromptButton::cancel("Cancel")
            ]),
            Some(2)
        );
        assert_eq!(escape_answer(&[ok("Cancel"), other("Remove")]), Some(0));
        assert_eq!(escape_answer(&[ok("OK")]), None);
    }
}
