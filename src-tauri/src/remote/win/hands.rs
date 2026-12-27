//! Mouse e teclado pelo `SendInput`. Pelo SYNC da pessoa, janelas abertas como administrador e a
//! tela de login não recebem estes gestos. Pelo serviço do sistema, recebem.

use std::{collections::BTreeSet, io, mem};

use windows::Win32::Foundation::RECT;
use windows_sys::Win32::UI::{
    Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
        KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, KEYEVENTF_UNICODE, MOUSEEVENTF_ABSOLUTE,
        MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN,
        MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
        MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT,
    },
    WindowsAndMessaging::{
        GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN,
    },
};

use super::output;
use crate::remote::{
    desk::Hands,
    keys,
    wire::{Button, Gesture},
};

type Post = Box<dyn Fn(&[INPUT]) -> io::Result<()> + Send>;

pub(super) struct Mouse {
    area: RECT,
    buttons: Vec<Button>,
    keys: BTreeSet<u16>,
    post: Post,
}

fn mouse(flags: u32, dx: i32, dy: i32, data: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: data as u32,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn key(scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: 0,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn press(code: u16, down: bool) -> INPUT {
    let extended = if code >> 8 == 0xE0 {
        KEYEVENTF_EXTENDEDKEY
    } else {
        0
    };
    let up = if down { 0 } else { KEYEVENTF_KEYUP };
    key(code & 0xFF, KEYEVENTF_SCANCODE | extended | up)
}

fn send(events: &[INPUT]) -> io::Result<()> {
    let sent = unsafe {
        SendInput(
            events.len() as u32,
            events.as_ptr(),
            mem::size_of::<INPUT>() as i32,
        )
    };
    if sent as usize == events.len() {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// De uma posição na tela escolhida para 0 a 65535 na área que junta todas as telas.
fn place(part: u16, start: i32, end: i32, all: i32, whole: i32) -> i32 {
    let size = f64::from((end - start).max(1));
    let point = f64::from(start) + (f64::from(part) / 65535.0 * size).min(size - 1.0);
    ((point - f64::from(all)) * 65535.0 / f64::from((whole - 1).max(1))).round() as i32
}

impl Mouse {
    pub(super) fn new(display: u32) -> io::Result<Self> {
        let mut mouse = Self::with(RECT::default(), Box::new(send));
        mouse.aim(display)?;
        Ok(mouse)
    }

    /// Só o teclado, sem saber onde a tela fica. Um clique no lugar errado seria pior que nenhum.
    pub(super) fn blind() -> Self {
        Self::with(RECT::default(), Box::new(send))
    }

    fn with(area: RECT, post: Post) -> Self {
        Self {
            area,
            buttons: Vec::new(),
            keys: BTreeSet::new(),
            post,
        }
    }

    fn button(&mut self, button: Button, down: bool) -> io::Result<()> {
        if self.buttons.contains(&button) == down {
            return Ok(());
        }
        if down {
            self.buttons.push(button);
        } else {
            self.buttons.retain(|held| *held != button);
        }
        let (on, off, data) = match button {
            Button::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
            Button::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
            Button::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
            Button::Back => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 1),
            Button::Forward => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 2),
        };
        (self.post)(&[mouse(if down { on } else { off }, 0, 0, data)])
    }

    fn key(&mut self, code: u16, down: bool) -> io::Result<()> {
        if down {
            self.keys.insert(code);
        } else if !self.keys.remove(&code) {
            // Uma tecla que esta sessão não apertou pertence a quem está aqui.
            return Ok(());
        }
        (self.post)(&[press(code, down)])
    }
}

impl Hands for Mouse {
    fn apply(&mut self, gesture: &Gesture) -> io::Result<()> {
        let pointing = !matches!(gesture, Gesture::Key { .. } | Gesture::Text { .. });
        if pointing && self.area.right <= self.area.left {
            return Err(io::ErrorKind::NotFound.into());
        }
        match gesture {
            Gesture::Move { x, y } => {
                let [left, top, width, height] = [
                    SM_XVIRTUALSCREEN,
                    SM_YVIRTUALSCREEN,
                    SM_CXVIRTUALSCREEN,
                    SM_CYVIRTUALSCREEN,
                ]
                .map(|index| unsafe { GetSystemMetrics(index) });
                (self.post)(&[mouse(
                    MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                    place(*x, self.area.left, self.area.right, left, width),
                    place(*y, self.area.top, self.area.bottom, top, height),
                    0,
                )])
            }
            Gesture::Button { button, down } => self.button(*button, *down),
            // Cem pixels de um navegador correspondem a um passo de 120 da roda.
            Gesture::Wheel { x, y } => {
                let steps = |pixels: i16| i32::from(pixels) * 6 / 5;
                let mut events = Vec::new();
                if *y != 0 {
                    events.push(mouse(MOUSEEVENTF_WHEEL, 0, 0, -steps(*y)));
                }
                if *x != 0 {
                    events.push(mouse(MOUSEEVENTF_HWHEEL, 0, 0, steps(*x)));
                }
                if events.is_empty() {
                    return Ok(());
                }
                (self.post)(&events)
            }
            Gesture::Key { code, down } => match keys::windows(code) {
                Some(code) => self.key(code, *down),
                None => Err(io::ErrorKind::InvalidInput.into()),
            },
            Gesture::Text { text } => {
                let events: Vec<_> = text
                    .encode_utf16()
                    .flat_map(|unit| {
                        [
                            key(unit, KEYEVENTF_UNICODE),
                            key(unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
                        ]
                    })
                    .collect();
                (self.post)(&events)
            }
        }
    }

    fn aim(&mut self, display: u32) -> io::Result<()> {
        self.area = output(display)?.1.DesktopCoordinates;
        Ok(())
    }
}

impl Drop for Mouse {
    fn drop(&mut self) {
        for button in self.buttons.clone() {
            let _ = self.button(button, false);
        }
        // Os atalhos por último, para nenhuma letra virar um comando.
        let modifier = |code: &u16| {
            matches!(
                code,
                0x1D | 0x2A | 0x36 | 0x38 | 0xE01D | 0xE038 | 0xE05B | 0xE05C
            )
        };
        let (modifiers, others): (Vec<_>, Vec<_>) = self.keys.iter().copied().partition(modifier);
        for code in others.into_iter().chain(modifiers) {
            let _ = self.key(code, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// Os eventos são montados e conferidos, mas nunca enviados ao sistema.
    #[test]
    fn gestures_become_events_and_nothing_stays_pressed() {
        let sent: Arc<Mutex<Vec<(u16, u32)>>> = Arc::default();
        let log = sent.clone();
        let post = move |events: &[INPUT]| {
            for event in events {
                log.lock().unwrap().push(unsafe {
                    if event.r#type == INPUT_KEYBOARD {
                        (event.Anonymous.ki.wScan, event.Anonymous.ki.dwFlags)
                    } else {
                        (0, event.Anonymous.mi.dwFlags)
                    }
                });
            }
            Ok(())
        };
        let mut hands = Mouse::with(
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            Box::new(post),
        );
        let key = |code: &str, down| Gesture::Key {
            code: code.into(),
            down,
        };
        hands.apply(&key("ControlLeft", true)).unwrap();
        hands.apply(&key("ArrowLeft", true)).unwrap();
        hands.apply(&key("KeyQ", false)).unwrap();
        hands.apply(&Gesture::Text { text: "ç".into() }).unwrap();
        let button = Gesture::Button {
            button: Button::Left,
            down: true,
        };
        hands.apply(&button).unwrap();
        hands.apply(&button).unwrap();
        drop(hands);
        let up = KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP;
        assert_eq!(
            *sent.lock().unwrap(),
            [
                (0x1D, KEYEVENTF_SCANCODE),
                (0x4B, KEYEVENTF_SCANCODE | KEYEVENTF_EXTENDEDKEY),
                (0xE7, KEYEVENTF_UNICODE),
                (0xE7, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
                (0, MOUSEEVENTF_LEFTDOWN),
                (0, MOUSEEVENTF_LEFTUP),
                (0x4B, up | KEYEVENTF_EXTENDEDKEY),
                (0x1D, up),
            ]
        );
    }

    #[test]
    fn a_second_display_on_the_left_is_reached() {
        // Duas telas de 1920 pixels, a segunda à esquerda da principal.
        assert_eq!(place(0, -1920, 0, -1920, 3840), 0);
        assert_eq!(place(65535, 0, 1920, -1920, 3840), 65535);
        assert!((place(0, 0, 1920, -1920, 3840) - 32776).abs() <= 1);
    }
}
