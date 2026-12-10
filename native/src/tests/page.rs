use crate::event::Level;
use crate::page::Message;
use rstest::rstest;

#[rstest]
#[case(r#"{"type":"console","level":"debug","text":"a"}"#, Level::Debug)]
#[case(r#"{"type":"console","level":"log","text":"a"}"#, Level::Info)]
#[case(r#"{"type":"console","level":"info","text":"a"}"#, Level::Info)]
#[case(r#"{"type":"console","level":"warn","text":"a"}"#, Level::Warn)]
#[case(r#"{"type":"console","level":"error","text":"a"}"#, Level::Error)]
fn console_message_has_its_level(#[case] body: &str, #[case] level: Level) {
    assert_eq!(serde_json::from_str::<Message>(body).unwrap(), Message::Console { level, text: "a".into() });
}

#[test]
fn cursor_message_names_the_cursor() {
    let message = serde_json::from_str::<Message>(r#"{"type":"cursor","cursor":"pointer"}"#).unwrap();
    assert_eq!(message, Message::Cursor { cursor: "pointer".into() });
}

#[rstest]
#[case("")]
#[case("{}")]
#[case(r#"{"type":"console","level":"loud","text":"a"}"#)]
#[case(r#"{"type":"unknown"}"#)]
fn other_messages_are_not_read(#[case] body: &str) {
    assert!(serde_json::from_str::<Message>(body).is_err());
}
