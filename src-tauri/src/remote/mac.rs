//! Tela, som, mouse e teclado no macOS: ScreenCaptureKit, VideoToolbox e eventos do sistema.

mod capture;
mod encoder;
mod hands;

use std::{io, sync::Arc};

use objc2_core_graphics::{
    CGDirectDisplayID, CGDisplayBounds, CGDisplayCopyDisplayMode, CGDisplayIsMain, CGDisplayMode,
    CGError, CGGetActiveDisplayList, CGPreflightPostEventAccess, CGPreflightScreenCaptureAccess,
    CGRequestPostEventAccess, CGRequestScreenCaptureAccess,
};
use objc2_foundation::{NSOperatingSystemVersion, NSProcessInfo};

use super::{
    desk::{Capture, Desk, Hands, Native, Shot, Sink},
    wire::Display,
};

pub(super) struct Mac;

fn at_least(major: isize) -> bool {
    NSProcessInfo::processInfo().isOperatingSystemAtLeastVersion(NSOperatingSystemVersion {
        majorVersion: major,
        minorVersion: 0,
        patchVersion: 0,
    })
}

/// Pontos de verdade da tela, e não os "pontos" de uma tela Retina.
fn pixels(display: CGDirectDisplayID) -> (u32, u32) {
    let mode = CGDisplayCopyDisplayMode(display);
    let size = (
        CGDisplayMode::pixel_width(mode.as_deref()) as u32,
        CGDisplayMode::pixel_height(mode.as_deref()) as u32,
    );
    if size.0 > 0 && size.1 > 0 {
        return size;
    }
    let bounds = CGDisplayBounds(display).size;
    (bounds.width as u32, bounds.height as u32)
}

fn active() -> io::Result<Vec<CGDirectDisplayID>> {
    let (mut found, mut count) = ([0; 16], 0);
    let code = unsafe { CGGetActiveDisplayList(16, found.as_mut_ptr(), &mut count) };
    if code != CGError::Success {
        return Err(io::Error::other("displays unavailable"));
    }
    Ok(found[..(count as usize).min(16)].to_vec())
}

impl Desk for Mac {
    fn native(&self) -> Native {
        // O som do sistema e a captura estável chegaram no macOS 13.
        let supported = at_least(13);
        Native {
            supported,
            screen: supported && CGPreflightScreenCaptureAccess(),
            input: supported && CGPreflightPostEventAccess(),
        }
    }

    fn displays(&self) -> io::Result<Vec<Display>> {
        Ok(active()?
            .into_iter()
            .map(|id| {
                let (width, height) = pixels(id);
                Display {
                    id,
                    width,
                    height,
                    primary: CGDisplayIsMain(id),
                }
            })
            .collect())
    }

    fn capture(&self, shot: Shot, sink: Arc<dyn Sink>) -> io::Result<Box<dyn Capture>> {
        let filter = capture::display(shot.display)?;
        let camera = capture::Camera::start(&filter, pixels(shot.display), shot, sink)?;
        Ok(Box::new(camera))
    }

    fn hands(&self, display: u32) -> io::Result<Box<dyn Hands>> {
        Ok(Box::new(hands::Mouse::new(display)?))
    }
}

/// Mostra o pedido do próprio macOS. Só depois de um clique de quem está aqui.
pub(super) fn request_screen() -> bool {
    CGRequestScreenCaptureAccess()
}

pub(super) fn request_input() -> bool {
    CGRequestPostEventAccess()
}
