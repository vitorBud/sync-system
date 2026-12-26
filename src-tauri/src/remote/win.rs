//! Tela, som, mouse e teclado no Windows: Windows Graphics Capture, Media Foundation, WASAPI e
//! `SendInput`. Ainda sem teste num PC, por isso aparece como experimental.

mod capture;
mod encoder;
pub(crate) mod guard;
mod hands;
mod screen;
mod sound;

use std::{io, sync::Arc};

use windows::{
    Graphics::Capture::GraphicsCaptureSession,
    Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1, IDXGIOutput, DXGI_OUTPUT_DESC,
    },
};

use super::{
    desk::{Capture, Desk, Hands, Native, Shot, Sink},
    wire::Display,
};

pub(super) struct Windows;

pub(super) fn failed(problem: windows::core::Error) -> io::Error {
    io::Error::other(problem)
}

/// Uma tela ligada, com a placa que a desenha. O número vale enquanto as telas não mudam.
struct Port {
    id: u32,
    adapter: IDXGIAdapter1,
    output: IDXGIOutput,
    about: DXGI_OUTPUT_DESC,
}

fn outputs() -> io::Result<Vec<Port>> {
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.map_err(failed)?;
    let mut found = Vec::new();
    for card in 0..16 {
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(card) }) else {
            break;
        };
        for port in 0..16 {
            let Ok(output) = (unsafe { adapter.EnumOutputs(port) }) else {
                break;
            };
            let about = unsafe { output.GetDesc() }.map_err(failed)?;
            if about.AttachedToDesktop.as_bool() {
                found.push(Port {
                    id: card << 8 | port,
                    adapter: adapter.clone(),
                    output,
                    about,
                });
            }
        }
    }
    Ok(found)
}

fn port(id: u32) -> io::Result<Port> {
    outputs()?
        .into_iter()
        .find(|port| port.id == id)
        .ok_or_else(|| io::ErrorKind::NotFound.into())
}

fn output(id: u32) -> io::Result<(IDXGIAdapter1, DXGI_OUTPUT_DESC)> {
    port(id).map(|port| (port.adapter, port.about))
}

fn displays() -> io::Result<Vec<Display>> {
    Ok(outputs()?
        .into_iter()
        .map(|port| {
            let area = port.about.DesktopCoordinates;
            Display {
                id: port.id,
                width: (area.right - area.left).unsigned_abs(),
                height: (area.bottom - area.top).unsigned_abs(),
                primary: area.left == 0 && area.top == 0,
            }
        })
        .collect())
}

impl Desk for Windows {
    fn native(&self) -> Native {
        // O Windows não pede permissão para capturar nem para enviar gestos. Janelas de
        // administrador ignoram os gestos, e isso só aparece no uso.
        Native {
            supported: GraphicsCaptureSession::IsSupported().unwrap_or(false),
            screen: true,
            input: true,
        }
    }

    fn displays(&self) -> io::Result<Vec<Display>> {
        displays()
    }

    fn capture(&self, shot: Shot, sink: Arc<dyn Sink>) -> io::Result<Box<dyn Capture>> {
        Ok(Box::new(capture::Camera::start(shot, sink)?))
    }

    fn hands(&self, display: u32) -> io::Result<Box<dyn Hands>> {
        Ok(Box::new(hands::Mouse::new(display)?))
    }
}
