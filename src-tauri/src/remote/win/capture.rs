//! A captura de uma tela. Tudo que é do Direct3D fica numa única thread.

use std::{
    io,
    mem::ManuallyDrop,
    slice,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc, Arc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use windows::{
    core::{factory, Interface},
    Foundation::TypedEventHandler,
    Graphics::{
        Capture::{
            Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem,
            GraphicsCaptureSession,
        },
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_UNKNOWN,
            Direct3D11::*,
            Dxgi::{
                Common::{
                    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_NV12, DXGI_RATIONAL,
                    DXGI_SAMPLE_DESC,
                },
                IDXGIAdapter, IDXGIDevice,
            },
        },
        Media::MediaFoundation::{MFShutdown, MFStartup, MFSTARTUP_LITE, MF_VERSION},
        System::{
            Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED},
            WinRT::{
                Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
                Graphics::Capture::IGraphicsCaptureItemInterop,
            },
        },
    },
};

use super::{
    encoder::Encoder,
    failed, output,
    sound::{clock, Sound},
};
use crate::remote::desk::{fit, Capture, Shot, Sink};

const WAIT: Duration = Duration::from_secs(8);
const TICK: Duration = Duration::from_millis(50);
/// Depois da última mudança, alguns quadros a mais deixam a imagem parada nítida.
const SETTLE: u8 = 4;
const STILL: Duration = Duration::from_millis(120);

pub(super) struct Orders {
    pub(super) over: AtomicBool,
    pub(super) key: AtomicBool,
    pub(super) kbps: AtomicU32,
}

pub(super) struct Camera {
    orders: Arc<Orders>,
    threads: Vec<JoinHandle<()>>,
}

impl Camera {
    pub(super) fn start(shot: Shot, sink: Arc<dyn Sink>) -> io::Result<Self> {
        let orders = Arc::new(Orders {
            over: AtomicBool::new(false),
            key: AtomicBool::new(true),
            kbps: AtomicU32::new(shot.kbps),
        });
        let mut camera = Self {
            orders: orders.clone(),
            threads: Vec::new(),
        };
        let (sender, started) = mpsc::sync_channel(1);
        let screen = sink.clone();
        camera.threads.push(
            thread::Builder::new()
                .name("sync-remote-frames".into())
                .spawn(move || {
                    let _system = System::enter();
                    match Film::open(shot) {
                        Err(problem) => {
                            let _ = sender.send(Err(problem));
                        }
                        Ok(mut film) => {
                            let _ = sender.send(Ok(()));
                            if film.run(shot, &orders, &*screen, &mut || true).is_err() {
                                screen.lost();
                            }
                        }
                    }
                })?,
        );
        // Qualquer saída daqui em diante encerra a thread pelo `Drop`.
        started
            .recv_timeout(WAIT)
            .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
        if shot.audio {
            camera.threads.push(sound(camera.orders.clone(), sink)?);
        }
        Ok(camera)
    }
}

/// Sem saída de som, a imagem continua, e uma saída que aparecer depois é usada.
pub(super) fn sound(orders: Arc<Orders>, sink: Arc<dyn Sink>) -> io::Result<JoinHandle<()>> {
    let open = move || !orders.over.load(Ordering::Acquire);
    thread::Builder::new()
        .name("sync-remote-sound".into())
        .spawn(move || {
            let _system = System::enter();
            while open() {
                if let Ok(sound) = Sound::open() {
                    while open() && sound.read(&*sink).is_ok() {
                        thread::sleep(Duration::from_millis(10));
                    }
                }
                for _ in 0..20 {
                    if open() {
                        thread::sleep(Duration::from_millis(50));
                    }
                }
            }
        })
}

impl Capture for Camera {
    fn set_rate(&self, kbps: u32) {
        self.orders.kbps.store(kbps, Ordering::Release);
    }
    fn refresh(&self) {
        self.orders.key.store(true, Ordering::Release);
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.orders.over.store(true, Ordering::Release);
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

/// COM e Media Foundation ligados nesta thread.
pub(super) struct System(bool);
impl System {
    pub(super) fn enter() -> Self {
        unsafe {
            let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let _ = MFStartup(MF_VERSION, MFSTARTUP_LITE);
            Self(com)
        }
    }
}
impl Drop for System {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
            if self.0 {
                CoUninitialize();
            }
        }
    }
}

/// De onde vêm as imagens.
pub(super) trait Source {
    /// Espera, no máximo este tempo, por algo novo na tela.
    fn wait(&mut self, wait: Duration);
    /// Escreve a imagem mais nova em NV12, sem folga entre as linhas. Falso quando nada mudou.
    fn take(&mut self, image: &mut Vec<u8>) -> io::Result<bool>;
}

/// Reduz e converte na placa de vídeo, e traz o resultado para a memória.
pub(super) struct Press {
    context: ID3D11DeviceContext,
    video: ID3D11VideoContext,
    processor: ID3D11VideoProcessor,
    /// A imagem a converter, do tamanho da tela.
    pub(super) from: ID3D11Texture2D,
    from_view: ID3D11VideoProcessorInputView,
    to: ID3D11Texture2D,
    to_view: ID3D11VideoProcessorOutputView,
    shelf: ID3D11Texture2D,
    size: (u32, u32),
}

/// O Windows Graphics Capture, que um programa comum pode usar.
struct Window {
    press: Press,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    arrived: mpsc::Receiver<()>,
    source: SizeInt32,
}

pub(super) struct Film {
    source: Box<dyn Source>,
    encoder: Encoder,
}

pub(super) fn missing() -> io::Error {
    io::Error::other("capture unavailable")
}

pub(super) fn texture(
    device: &ID3D11Device,
    (width, height): (u32, u32),
    format: DXGI_FORMAT,
    read: bool,
    misc: D3D11_RESOURCE_MISC_FLAG,
) -> io::Result<ID3D11Texture2D> {
    let about = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: if read {
            D3D11_USAGE_STAGING
        } else {
            D3D11_USAGE_DEFAULT
        },
        BindFlags: if read {
            0
        } else {
            D3D11_BIND_RENDER_TARGET.0 as u32
        },
        CPUAccessFlags: if read {
            D3D11_CPU_ACCESS_READ.0 as u32
        } else {
            0
        },
        MiscFlags: misc.0 as u32,
    };
    let mut texture = None;
    unsafe { device.CreateTexture2D(&about, None, Some(&mut texture)) }.map_err(failed)?;
    texture.ok_or_else(missing)
}

/// Direct3D na placa que desenha a tela, pronto para mais de uma thread.
pub(super) fn device(adapter: &IDXGIAdapter) -> io::Result<(ID3D11Device, ID3D11DeviceContext)> {
    let (mut device, mut context) = (None, None);
    unsafe {
        D3D11CreateDevice(
            adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )
    }
    .map_err(failed)?;
    let device = device.ok_or_else(missing)?;
    let context = context.ok_or_else(missing)?;
    // A captura e a conversão usam a mesma placa em threads diferentes.
    let shared: ID3D11Multithread = context.cast().map_err(failed)?;
    let _ = unsafe { shared.SetMultithreadProtected(true) };
    Ok((device, context))
}

impl Press {
    pub(super) fn new(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        whole: (u32, u32),
        size: (u32, u32),
        fps: u8,
        misc: D3D11_RESOURCE_MISC_FLAG,
    ) -> io::Result<Self> {
        let video: ID3D11VideoDevice = device.cast().map_err(failed)?;
        let rate = DXGI_RATIONAL {
            Numerator: fps.into(),
            Denominator: 1,
        };
        let content = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: rate,
            InputWidth: whole.0,
            InputHeight: whole.1,
            OutputFrameRate: rate,
            OutputWidth: size.0,
            OutputHeight: size.1,
            Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
        };
        let list = unsafe { video.CreateVideoProcessorEnumerator(&content) }.map_err(failed)?;
        let processor = unsafe { video.CreateVideoProcessor(&list, 0) }.map_err(failed)?;
        let plain = D3D11_RESOURCE_MISC_FLAG(0);
        let from = texture(device, whole, DXGI_FORMAT_B8G8R8A8_UNORM, false, misc)?;
        let to = texture(device, size, DXGI_FORMAT_NV12, false, plain)?;
        let shelf = texture(device, size, DXGI_FORMAT_NV12, true, plain)?;
        let (mut from_view, mut to_view) = (None, None);
        unsafe {
            video
                .CreateVideoProcessorInputView(
                    &from,
                    &list,
                    &D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                        ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                        ..Default::default()
                    },
                    Some(&mut from_view),
                )
                .map_err(failed)?;
            video
                .CreateVideoProcessorOutputView(
                    &to,
                    &list,
                    &D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                        ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                        ..Default::default()
                    },
                    Some(&mut to_view),
                )
                .map_err(failed)?;
        }
        let video: ID3D11VideoContext = context.cast().map_err(failed)?;
        unsafe {
            video.VideoProcessorSetStreamFrameFormat(
                &processor,
                0,
                D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            );
            // Bits da estrutura: RGB completo na entrada; BT.709 com faixa de vídeo na saída.
            video.VideoProcessorSetStreamColorSpace(
                &processor,
                0,
                &D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 0 },
            );
            video.VideoProcessorSetOutputColorSpace(
                &processor,
                &D3D11_VIDEO_PROCESSOR_COLOR_SPACE {
                    _bitfield: 1 << 2 | 1 << 4,
                },
            );
        }
        Ok(Self {
            context: context.clone(),
            video,
            processor,
            from,
            from_view: from_view.ok_or_else(missing)?,
            to,
            to_view: to_view.ok_or_else(missing)?,
            shelf,
            size,
        })
    }

    /// Converte o que está em `from`.
    pub(super) fn print(&self, image: &mut Vec<u8>) -> io::Result<()> {
        unsafe {
            let mut stream = D3D11_VIDEO_PROCESSOR_STREAM {
                Enable: true.into(),
                pInputSurface: ManuallyDrop::new(Some(self.from_view.clone())),
                ..Default::default()
            };
            let done = self.video.VideoProcessorBlt(
                &self.processor,
                &self.to_view,
                0,
                slice::from_ref(&stream),
            );
            ManuallyDrop::drop(&mut stream.pInputSurface);
            done.map_err(failed)?;
            self.context.CopyResource(&self.shelf, &self.to);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&self.shelf, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .map_err(failed)?;
            let (width, rows) = (self.size.0 as usize, self.size.1 as usize * 3 / 2);
            image.clear();
            for row in 0..rows {
                let line = mapped
                    .pData
                    .cast::<u8>()
                    .add(row * mapped.RowPitch as usize);
                image.extend_from_slice(slice::from_raw_parts(line, width));
            }
            self.context.Unmap(&self.shelf, 0);
        }
        Ok(())
    }
}

impl Window {
    fn open(shot: Shot) -> io::Result<(Self, (u32, u32))> {
        let (adapter, about) = output(shot.display)?;
        let (device, context) = device(&adapter.cast().map_err(failed)?)?;
        let interop =
            factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>().map_err(failed)?;
        let item: GraphicsCaptureItem =
            unsafe { interop.CreateForMonitor(about.Monitor) }.map_err(failed)?;
        let source = item.Size().map_err(failed)?;
        let whole = (
            u32::try_from(source.Width).map_err(|_| missing())?,
            u32::try_from(source.Height).map_err(|_| missing())?,
        );
        if whole.0 == 0 || whole.1 == 0 {
            return Err(missing());
        }
        let size = fit(whole, shot.height);
        let plain = D3D11_RESOURCE_MISC_FLAG(0);
        let press = Press::new(&device, &context, whole, size, shot.fps, plain)?;
        let graphics: IDXGIDevice = device.cast().map_err(failed)?;
        let graphics: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&graphics) }
            .and_then(|device| device.cast())
            .map_err(failed)?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &graphics,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            source,
        )
        .map_err(failed)?;
        let (sender, arrived) = mpsc::sync_channel(1);
        pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
            let _ = sender.try_send(());
            Ok(())
        }))
        .map_err(failed)?;
        let session = pool.CreateCaptureSession(&item).map_err(failed)?;
        // Versões antigas do Windows 10 sempre mostram o ponteiro e não têm este ajuste.
        let _ = session.SetIsCursorCaptureEnabled(true);
        let window = Self {
            press,
            pool,
            session,
            arrived,
            source,
        };
        window.session.StartCapture().map_err(failed)?;
        Ok((window, size))
    }

    fn newest(&self) -> Option<Direct3D11CaptureFrame> {
        let mut newest = None;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            newest = Some(frame);
        }
        newest
    }
}

impl Source for Window {
    fn wait(&mut self, wait: Duration) {
        let _ = self.arrived.recv_timeout(wait);
    }

    fn take(&mut self, image: &mut Vec<u8>) -> io::Result<bool> {
        let Some(frame) = self.newest() else {
            return Ok(false);
        };
        if frame.ContentSize().map_err(failed)? != self.source {
            // A resolução mudou. A captura recomeça do tamanho novo.
            return Err(io::ErrorKind::InvalidData.into());
        }
        unsafe {
            let access: IDirect3DDxgiInterfaceAccess = frame
                .Surface()
                .and_then(|surface| surface.cast())
                .map_err(failed)?;
            let shown: ID3D11Texture2D = access.GetInterface().map_err(failed)?;
            self.press.context.CopyResource(&self.press.from, &shown);
        }
        self.press.print(image)?;
        let _ = frame.Close();
        Ok(true)
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

impl Film {
    fn open(shot: Shot) -> io::Result<Self> {
        let (window, size) = Window::open(shot)?;
        Self::with(Box::new(window), size, shot)
    }

    pub(super) fn with(source: Box<dyn Source>, size: (u32, u32), shot: Shot) -> io::Result<Self> {
        Ok(Self {
            source,
            encoder: Encoder::new(size, shot.fps, shot.kbps)?,
        })
    }

    /// Filma até `orders` encerrar. `still` falso diz que a tela filmada saiu da frente.
    pub(super) fn run(
        &mut self,
        shot: Shot,
        orders: &Orders,
        sink: &dyn Sink,
        still: &mut dyn FnMut() -> bool,
    ) -> io::Result<()> {
        let pause = Duration::from_micros(950_000 / u64::from(shot.fps.max(1)));
        let (mut image, mut kbps) = (Vec::new(), shot.kbps);
        let (mut changed, mut sent) = (Instant::now(), None::<Instant>);
        let (mut waiting, mut settle, mut last) = (false, 0u8, 0u64);
        while !orders.over.load(Ordering::Acquire) {
            if !still() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            self.source.wait(if waiting { TICK / 25 } else { TICK });
            let wanted = orders.kbps.load(Ordering::Acquire);
            if wanted != kbps {
                kbps = wanted;
                self.encoder.set_rate(kbps);
            }
            // Fora do ritmo ou sem espaço, o quadro nem é convertido. O próximo já é mais novo.
            let early = sent.is_some_and(|sent| sent.elapsed() < pause);
            if early || !sink.room() {
                waiting = true;
                continue;
            }
            if self.source.take(&mut image)? {
                (changed, settle, waiting) = (Instant::now(), SETTLE, true);
            }
            let settling = settle > 0 && changed.elapsed() > STILL;
            settle -= settling as u8;
            let key = orders.key.load(Ordering::Acquire);
            if image.is_empty() || !(waiting || settling || key) {
                continue;
            }
            orders.key.store(false, Ordering::Release);
            (waiting, sent) = (false, Some(Instant::now()));
            last = clock().max(last + 1);
            for (key, at, data) in self.encoder.encode(&image, last, key)? {
                sink.video(key, at, &data);
            }
        }
        Ok(())
    }
}
