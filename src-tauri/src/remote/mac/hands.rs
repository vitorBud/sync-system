//! Mouse e teclado por eventos do sistema. Exige a permissão de Acessibilidade.

use std::{
    collections::BTreeSet,
    io,
    time::{Duration, Instant},
};

use objc2_core_foundation::{CFRetained, CGPoint, CGRect};
use objc2_core_graphics::{
    CGDisplayBounds, CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID,
    CGEventTapLocation, CGEventType, CGMouseButton, CGScrollEventUnit,
};

use crate::remote::{
    desk::Hands,
    keys,
    wire::{Button, Gesture},
};

/// Dois cliques neste prazo e quase no mesmo lugar contam como clique duplo.
const AGAIN: Duration = Duration::from_millis(500);
const NEAR: f64 = 5.0;

pub(super) struct Mouse {
    source: CFRetained<CGEventSource>,
    bounds: CGRect,
    at: CGPoint,
    buttons: Vec<Button>,
    keys: BTreeSet<u16>,
    click: Option<(Button, Instant, CGPoint, i64)>,
    post: Box<dyn Fn(&CGEvent) + Send>,
}

// A fonte de eventos só é usada por quem tem o `Mouse`.
unsafe impl Send for Mouse {}

fn modifier(key: u16) -> Option<CGEventFlags> {
    Some(match key {
        0x38 | 0x3C => CGEventFlags::MaskShift,
        0x3B | 0x3E => CGEventFlags::MaskControl,
        0x3A | 0x3D => CGEventFlags::MaskAlternate,
        0x37 | 0x36 => CGEventFlags::MaskCommand,
        _ => return None,
    })
}

fn number(button: Button) -> u32 {
    match button {
        Button::Left => 0,
        Button::Right => 1,
        Button::Middle => 2,
        Button::Back => 3,
        Button::Forward => 4,
    }
}

fn missing() -> io::Error {
    io::Error::other("input event unavailable")
}

impl Mouse {
    pub(super) fn new(display: u32) -> io::Result<Self> {
        Self::with(
            display,
            Box::new(|event| CGEvent::post(CGEventTapLocation::HIDEventTap, Some(event))),
        )
    }

    fn with(display: u32, post: Box<dyn Fn(&CGEvent) + Send>) -> io::Result<Self> {
        let source =
            CGEventSource::new(CGEventSourceStateID::HIDSystemState).ok_or_else(missing)?;
        let mut mouse = Self {
            source,
            bounds: CGRect::default(),
            at: CGPoint::default(),
            buttons: Vec::new(),
            keys: BTreeSet::new(),
            click: None,
            post,
        };
        mouse.aim(display)?;
        Ok(mouse)
    }

    fn modifiers(&self) -> CGEventFlags {
        self.keys
            .iter()
            .filter_map(|key| modifier(*key))
            .fold(CGEventFlags::empty(), |all, flag| all | flag)
    }

    fn send(&self, event: Option<CFRetained<CGEvent>>) -> io::Result<()> {
        let event = event.ok_or_else(missing)?;
        // As marcas próprias da tecla, como as das setas, ficam. As de atalho são as daqui.
        let ours = CGEventFlags::MaskShift
            | CGEventFlags::MaskControl
            | CGEventFlags::MaskAlternate
            | CGEventFlags::MaskCommand;
        let flags = CGEvent::flags(Some(&event)) - ours;
        CGEvent::set_flags(Some(&event), flags | self.modifiers());
        (self.post)(&event);
        Ok(())
    }

    fn pointer(&self, kind: CGEventType, button: Button, clicks: i64) -> io::Result<()> {
        let event = CGEvent::new_mouse_event(
            Some(&self.source),
            kind,
            self.at,
            CGMouseButton(number(button)),
        );
        CGEvent::set_integer_value_field(
            event.as_deref(),
            CGEventField::MouseEventClickState,
            clicks,
        );
        self.send(event)
    }

    fn moved(&mut self, x: u16, y: u16) -> io::Result<()> {
        let place = |start: f64, size: f64, part: u16| {
            start + (f64::from(part) / 65535.0 * size).min(size - 1.0)
        };
        self.at = CGPoint {
            x: place(self.bounds.origin.x, self.bounds.size.width, x),
            y: place(self.bounds.origin.y, self.bounds.size.height, y),
        };
        match self.buttons.last().copied() {
            None => self.pointer(CGEventType::MouseMoved, Button::Left, 0),
            Some(Button::Left) => self.pointer(CGEventType::LeftMouseDragged, Button::Left, 1),
            Some(Button::Right) => self.pointer(CGEventType::RightMouseDragged, Button::Right, 1),
            Some(other) => self.pointer(CGEventType::OtherMouseDragged, other, 1),
        }
    }

    fn button(&mut self, button: Button, down: bool) -> io::Result<()> {
        if self.buttons.contains(&button) == down {
            return Ok(());
        }
        let now = Instant::now();
        let clicks = match self.click {
            Some((last, _, _, clicks)) if !down && last == button => clicks,
            Some((last, when, at, clicks))
                if last == button
                    && now.duration_since(when) < AGAIN
                    && (at.x - self.at.x).abs() <= NEAR
                    && (at.y - self.at.y).abs() <= NEAR =>
            {
                clicks % 3 + 1
            }
            _ => 1,
        };
        if down {
            self.buttons.push(button);
            self.click = Some((button, now, self.at, clicks));
        } else {
            self.buttons.retain(|held| *held != button);
        }
        let kind = match (button, down) {
            (Button::Left, true) => CGEventType::LeftMouseDown,
            (Button::Left, false) => CGEventType::LeftMouseUp,
            (Button::Right, true) => CGEventType::RightMouseDown,
            (Button::Right, false) => CGEventType::RightMouseUp,
            (_, true) => CGEventType::OtherMouseDown,
            (_, false) => CGEventType::OtherMouseUp,
        };
        self.pointer(kind, button, clicks)
    }

    fn key(&mut self, code: u16, down: bool) -> io::Result<()> {
        if down {
            self.keys.insert(code);
        } else if !self.keys.remove(&code) {
            // Uma tecla que esta sessão não apertou pertence a quem está aqui.
            return Ok(());
        }
        self.send(CGEvent::new_keyboard_event(Some(&self.source), code, down))
    }

    fn text(&self, text: &str) -> io::Result<()> {
        for letter in text.chars() {
            let mut units = [0; 2];
            let units = letter.encode_utf16(&mut units);
            for down in [true, false] {
                let event =
                    CGEvent::new_keyboard_event(Some(&self.source), 0, down).ok_or_else(missing)?;
                unsafe {
                    CGEvent::keyboard_set_unicode_string(
                        Some(&event),
                        units.len() as _,
                        units.as_ptr(),
                    );
                }
                CGEvent::set_flags(Some(&event), CGEventFlags::empty());
                (self.post)(&event);
            }
        }
        Ok(())
    }
}

impl Hands for Mouse {
    fn apply(&mut self, gesture: &Gesture) -> io::Result<()> {
        match gesture {
            Gesture::Move { x, y } => self.moved(*x, *y),
            Gesture::Button { button, down } => self.button(*button, *down),
            Gesture::Wheel { x, y } => self.send(CGEvent::new_scroll_wheel_event2(
                Some(&self.source),
                CGScrollEventUnit::Pixel,
                2,
                -i32::from(*y),
                -i32::from(*x),
                0,
            )),
            Gesture::Key { code, down } => match keys::mac(code) {
                Some(key) => self.key(key, *down),
                None => Err(io::ErrorKind::InvalidInput.into()),
            },
            Gesture::Text { text } => self.text(text),
        }
    }

    fn aim(&mut self, display: u32) -> io::Result<()> {
        let bounds = CGDisplayBounds(display);
        if bounds.size.width < 1.0 || bounds.size.height < 1.0 {
            return Err(io::ErrorKind::NotFound.into());
        }
        self.bounds = bounds;
        Ok(())
    }
}

impl Drop for Mouse {
    fn drop(&mut self) {
        for button in self.buttons.clone() {
            let _ = self.button(button, false);
        }
        // Os atalhos por último, para nenhuma letra virar um comando.
        let (modifiers, others): (Vec<_>, Vec<_>) = self
            .keys
            .iter()
            .copied()
            .partition(|key| modifier(*key).is_some());
        for key in others.into_iter().chain(modifiers) {
            let _ = self.key(key, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_core_graphics::CGMainDisplayID;
    use std::sync::{Arc, Mutex};

    /// Os eventos são montados e conferidos, mas nunca enviados ao sistema.
    #[test]
    fn gestures_become_events_and_nothing_stays_pressed() {
        let sent: Arc<Mutex<Vec<(CGEventType, i64, CGEventFlags, i64)>>> = Arc::default();
        let log = sent.clone();
        let post = move |event: &CGEvent| {
            let field = |field| CGEvent::integer_value_field(Some(event), field);
            log.lock().unwrap().push((
                CGEvent::r#type(Some(event)),
                field(CGEventField::KeyboardEventKeycode),
                CGEvent::flags(Some(event)),
                field(CGEventField::MouseEventClickState),
            ));
        };
        let Ok(mut mouse) = Mouse::with(CGMainDisplayID(), Box::new(post)) else {
            // Sem tela, como em algumas máquinas do CI, não há onde apontar.
            assert!(std::env::var_os("CI").is_some());
            return;
        };
        let last = || *sent.lock().unwrap().last().unwrap();
        let key = |code: &str, down| Gesture::Key {
            code: code.into(),
            down,
        };
        let button = |down| Gesture::Button {
            button: Button::Left,
            down,
        };
        mouse.apply(&Gesture::Move { x: 0, y: 65535 }).unwrap();
        assert_eq!(last().0, CGEventType::MouseMoved);
        assert!(mouse.at.y < mouse.bounds.origin.y + mouse.bounds.size.height);
        for clicks in [1, 2] {
            mouse.apply(&button(true)).unwrap();
            assert_eq!((last().0, last().3), (CGEventType::LeftMouseDown, clicks));
            mouse.apply(&button(false)).unwrap();
            assert_eq!((last().0, last().3), (CGEventType::LeftMouseUp, clicks));
        }
        // Soltar o que não foi apertado aqui não faz nada.
        let count = sent.lock().unwrap().len();
        mouse.apply(&button(false)).unwrap();
        mouse.apply(&key("KeyQ", false)).unwrap();
        assert_eq!(sent.lock().unwrap().len(), count);

        mouse.apply(&key("MetaLeft", true)).unwrap();
        mouse.apply(&key("KeyC", true)).unwrap();
        assert_eq!((last().0, last().1), (CGEventType::KeyDown, 8));
        assert!(last().2.contains(CGEventFlags::MaskCommand));
        assert!(!last().2.contains(CGEventFlags::MaskShift));
        mouse.apply(&button(true)).unwrap();
        mouse.apply(&Gesture::Move { x: 9, y: 9 }).unwrap();
        assert_eq!(last().0, CGEventType::LeftMouseDragged);
        mouse.apply(&Gesture::Text { text: "ç".into() }).unwrap();
        assert!(!last().2.contains(CGEventFlags::MaskCommand));

        let before = sent.lock().unwrap().len();
        drop(mouse);
        let sent = sent.lock().unwrap();
        let after: Vec<_> = sent[before..].iter().map(|event| event.1).collect();
        assert_eq!(after.len(), 3);
        assert_eq!(after[1..], [8, 0x37]);
    }
}
