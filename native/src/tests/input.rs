use crate::input::{Key, Stroke, MOD_CTRL};
use rstest::rstest;

const CTRL: i32 = MOD_CTRL & 0x40;
const ARROW_LEFT: i32 = 0x4000_0050;

fn key(keycode: i32, scancode: i32, modifiers: i32) -> Key {
    Key { pressed: true, keycode, scancode, modifiers }
}

#[rstest]
#[case('a' as i32, 4, 0, Some('a'))]
#[case('a' as i32, 4, CTRL, None)]
#[case(ARROW_LEFT, 80, 0, None)]
#[case(8, 42, 0, None)]
fn a_key_types_only_on_its_own(#[case] keycode: i32, #[case] scancode: i32, #[case] modifiers: i32,
    #[case] typed: Option<char>) {
    assert_eq!(key(keycode, scancode, modifiers).typed_character(), typed);
}

#[test]
fn a_typing_key_has_no_stroke() {
    assert!(key('a' as i32, 4, 0).stroke().is_none());
}

#[test]
fn a_shortcut_follows_the_layout() {
    let Some(Stroke::Letter { letter, us, physical }) = key('z' as i32, 28, CTRL).stroke() else {
        panic!("not a letter")
    };
    assert_eq!(letter, 'z');
    assert_eq!(us.map(|info| info.scancode), Some(29));
    assert_eq!(physical.map(|info| info.scancode), Some(28));
}

#[rstest]
#[case(ARROW_LEFT, 80)]
#[case(8, 42)]
fn a_key_that_types_nothing_is_named_by_its_place(#[case] keycode: i32, #[case] scancode: i32) {
    let Some(Stroke::Named(info)) = key(keycode, scancode, 0).stroke() else { panic!("not named") };
    assert_eq!(info.scancode, scancode);
    assert!(!info.key.is_empty());
}

#[test]
fn an_unknown_key_has_no_stroke() {
    assert!(key(0x4000_0fff, 999, 0).stroke().is_none());
}
