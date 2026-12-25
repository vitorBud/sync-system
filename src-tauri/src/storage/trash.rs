//! Envio à Lixeira do sistema. Não existe outro caminho: se a Lixeira não aceitar, o arquivo fica
//! onde está.

use std::{io, path::Path};

/// Os testes usam uma pasta no lugar da Lixeira da pessoa.
pub(super) trait Bin: Send + Sync {
    fn send(&self, path: &Path) -> io::Result<()>;
}

pub(super) struct System;

#[cfg(target_os = "macos")]
impl Bin for System {
    fn send(&self, path: &Path) -> io::Result<()> {
        use objc2_foundation::{NSFileManager, NSString, NSURL};
        let text = path.to_str().ok_or(io::ErrorKind::InvalidInput)?;
        let address = NSURL::fileURLWithPath(&NSString::from_str(text));
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&address, None)
            .map_err(|_| io::Error::other("trash refused"))
    }
}

#[cfg(windows)]
impl Bin for System {
    fn send(&self, path: &Path) -> io::Result<()> {
        let path = path.to_owned();
        // A operação do Explorer exige um apartamento COM próprio.
        std::thread::spawn(move || unsafe { native::recycle(&path) })
            .join()
            .map_err(|_| io::Error::other("trash failed"))?
            .map_err(|_| io::Error::other("trash refused"))
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
impl Bin for System {
    fn send(&self, _: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

#[cfg(windows)]
mod native {
    use std::{
        path::Path,
        sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        },
    };

    use windows::{
        core::{implement, Ref, Result, HRESULT, HSTRING, PCWSTR},
        Win32::{
            Foundation::{E_ABORT, E_FAIL},
            System::Com::{
                CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL,
                COINIT_APARTMENTTHREADED,
            },
            UI::Shell::{
                FileOperation, IFileOperation, IFileOperationProgressSink,
                IFileOperationProgressSink_Impl, IShellItem, SHCreateItemFromParsingName,
                FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION,
                FOF_NOERRORUI, FOF_SILENT, TSF_DELETE_RECYCLE_IF_POSSIBLE,
            },
        },
    };

    /// O Windows apaga de vez o que não cabe na Lixeira. Este vigia recusa antes disso.
    #[implement(IFileOperationProgressSink)]
    struct Guard {
        recycled: Arc<AtomicBool>,
    }

    impl IFileOperationProgressSink_Impl for Guard_Impl {
        fn StartOperations(&self) -> Result<()> {
            Ok(())
        }
        fn FinishOperations(&self, _: HRESULT) -> Result<()> {
            Ok(())
        }
        fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
            Err(E_ABORT.into())
        }
        fn PostRenameItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: &PCWSTR,
            _: HRESULT,
            _: Ref<IShellItem>,
        ) -> Result<()> {
            Ok(())
        }
        fn PreMoveItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: Ref<IShellItem>,
            _: &PCWSTR,
        ) -> Result<()> {
            Err(E_ABORT.into())
        }
        fn PostMoveItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: Ref<IShellItem>,
            _: &PCWSTR,
            _: HRESULT,
            _: Ref<IShellItem>,
        ) -> Result<()> {
            Ok(())
        }
        fn PreCopyItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: Ref<IShellItem>,
            _: &PCWSTR,
        ) -> Result<()> {
            Err(E_ABORT.into())
        }
        fn PostCopyItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: Ref<IShellItem>,
            _: &PCWSTR,
            _: HRESULT,
            _: Ref<IShellItem>,
        ) -> Result<()> {
            Ok(())
        }
        fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> Result<()> {
            if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
                return Err(E_ABORT.into());
            }
            Ok(())
        }
        fn PostDeleteItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            result: HRESULT,
            created: Ref<IShellItem>,
        ) -> Result<()> {
            if result.is_ok() && !created.is_null() {
                self.recycled.store(true, Ordering::Release);
            }
            Ok(())
        }
        fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
            Err(E_ABORT.into())
        }
        fn PostNewItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: &PCWSTR,
            _: &PCWSTR,
            _: u32,
            _: HRESULT,
            _: Ref<IShellItem>,
        ) -> Result<()> {
            Ok(())
        }
        fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> {
            Ok(())
        }
        fn ResetTimer(&self) -> Result<()> {
            Ok(())
        }
        fn PauseTimer(&self) -> Result<()> {
            Ok(())
        }
        fn ResumeTimer(&self) -> Result<()> {
            Ok(())
        }
    }

    pub(super) unsafe fn recycle(path: &Path) -> Result<()> {
        struct Com;
        impl Drop for Com {
            fn drop(&mut self) {
                unsafe { CoUninitialize() };
            }
        }
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _com = Com;
        // O Explorer não aceita o prefixo de caminho longo.
        let text = path.to_string_lossy();
        let name = HSTRING::from(text.trim_start_matches(r"\\?\"));
        let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        operation.SetOperationFlags(
            FOF_ALLOWUNDO
                | FOF_NOCONFIRMATION
                | FOF_SILENT
                | FOF_NOERRORUI
                | FOFX_EARLYFAILURE
                | FOFX_RECYCLEONDELETE,
        )?;
        let item: IShellItem = SHCreateItemFromParsingName(&name, None)?;
        let recycled = Arc::new(AtomicBool::new(false));
        let guard: IFileOperationProgressSink = Guard {
            recycled: recycled.clone(),
        }
        .into();
        operation.DeleteItem(&item, &guard)?;
        operation.PerformOperations()?;
        if operation.GetAnyOperationsAborted()?.as_bool() || !recycled.load(Ordering::Acquire) {
            return Err(E_FAIL.into());
        }
        Ok(())
    }
}
