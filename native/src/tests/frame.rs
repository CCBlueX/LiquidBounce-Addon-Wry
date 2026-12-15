use crate::frame::{Frame, PixelSlot, Pixels};

fn pixels(value: u8) -> Pixels {
    Pixels { data: vec![value; 16], width: 2, height: 2, stride: 8, bgra: true }
}

fn first_byte(frame: Option<Frame>) -> Option<u8> {
    match frame? {
        Frame::Pixels { data, len: 16, width: 2, height: 2, stride: 8, bgra: true, .. } => Some(unsafe { *data }),
        _ => None,
    }
}

#[test]
fn only_the_newest_frame_is_taken() {
    let mut slot = PixelSlot::default();
    slot.put(pixels(1));
    slot.put(pixels(2));
    assert_eq!(first_byte(slot.take()), Some(2));
    assert!(slot.take().is_none());
}

#[test]
fn a_taken_frame_stays_until_the_next_one_is_taken() {
    let mut slot = PixelSlot::default();
    slot.put(pixels(1));
    let Some(Frame::Pixels { data, .. }) = slot.take() else { panic!("no frame") };
    slot.put(pixels(2));
    slot.put(pixels(3));
    assert_eq!(unsafe { *data }, 1);
    assert_eq!(first_byte(slot.take()), Some(3));
}

#[test]
fn a_dropped_frame_lends_its_buffer() {
    let mut slot = PixelSlot::default();
    slot.put(pixels(1));
    slot.clear();
    assert!(slot.take().is_none());
    assert_eq!(slot.buffer().capacity(), 16);
    assert_eq!(slot.buffer().capacity(), 0);
}
