//! The Recycle Bin, through the call Explorer itself deletes with (`IFileOperation`). That call deletes for good
//! what the bin does not take, so each item is asked about first and nothing goes that way.

use super::in_use::{patiently, remove_file, rename};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{E_ABORT, ERROR_SHARING_VIOLATION};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows::Win32::UI::Shell::{
    COPYENGINE_E_ACCESS_DENIED_SRC, COPYENGINE_E_SHARING_VIOLATION_DEST, COPYENGINE_E_SHARING_VIOLATION_SRC,
    FILEOPERATION_FLAGS, FOF_ALLOWUNDO, FOF_NO_UI, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FileOperation,
    IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem,
    SHCreateItemFromParsingName, SIGDN_FILESYSPATH, TSF_DELETE_RECYCLE_IF_POSSIBLE,
};
use windows::core::{HRESULT, HSTRING, PCWSTR, Ref, implement};

/// Move `path` to the Recycle Bin; where in it. A folder goes in one move, so one in use stays whole, under its
/// name: it is the person's own, and is never moved aside to find out.
pub fn trash(path: &Path) -> anyhow::Result<PathBuf> {
    // The call wants a thread set up for it, which no thread of the service is.
    let went = std::thread::scope(|s| s.spawn(|| patiently(path, || false, || recycle(path))).join());
    Ok(went.map_err(|_| anyhow::anyhow!("移到回收站的线程意外结束"))??)
}

/// Put what `trash` moved to `went` at `to`. Beside it the bin keeps a file that says where it came from
/// (`$I…` for `$R…`), without which it would list something that is not there.
pub fn put_back(went: &Path, to: &Path) -> std::io::Result<()> {
    rename(went, to)?;
    if let Some(rest) = went.file_name().and_then(|n| n.to_str()?.strip_prefix("$R")) {
        // Left behind, the bin shows an item that cannot be opened, until it is emptied.
        let _ = remove_file(&went.with_file_name(format!("$I{rest}")));
    }
    Ok(())
}

/// What became of the one item an operation deletes.
#[derive(Default)]
struct Outcome {
    refused: bool,
    failed: Option<windows::core::Error>,
    went: Option<PathBuf>,
}

fn recycle(path: &Path) -> io::Result<PathBuf> {
    let _com = Com::start()?;
    let outcome = Arc::new(Mutex::new(Outcome::default()));
    let sink: IFileOperationProgressSink = Watch(outcome.clone()).into();
    // SAFETY: each is called on the thread `Com` set up, with objects that outlive the call.
    let done = unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        // Nobody is asked anything: there may be no desktop to ask on.
        let flags = FILEOPERATION_FLAGS(FOF_ALLOWUNDO.0 | FOF_NO_UI.0 | FOFX_RECYCLEONDELETE.0 | FOFX_EARLYFAILURE.0);
        operation.SetOperationFlags(flags)?;
        operation.DeleteItem(&item, &sink)?;
        operation.PerformOperations()
    };
    let outcome = std::mem::take(&mut *outcome.lock().unwrap());
    if outcome.refused {
        return Err(io::Error::other("回收站放不下它，或者这个磁盘没有开回收站；没有删除"));
    }
    if let Some(err) = outcome.failed {
        // What is open in a folder, or a program that works there, is said of the place it would go to.
        let busy = [
            COPYENGINE_E_SHARING_VIOLATION_SRC,
            COPYENGINE_E_SHARING_VIOLATION_DEST,
            COPYENGINE_E_ACCESS_DENIED_SRC,
            ERROR_SHARING_VIOLATION.to_hresult(),
        ];
        if busy.contains(&err.code()) {
            return Err(io::Error::from_raw_os_error(ERROR_SHARING_VIOLATION.0 as i32));
        }
        return Err(err.into());
    }
    done?;
    outcome.went.ok_or_else(|| io::Error::other("回收站没有说放到了哪里"))
}

/// The thread's use of COM, given back when dropped.
struct Com;

impl Com {
    fn start() -> windows::core::Result<Com> {
        // SAFETY: on a new thread, which nothing set up before.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok()? };
        Ok(Com)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: once for the one start.
        unsafe { CoUninitialize() };
    }
}

/// Told of each step of an operation.
#[implement(IFileOperationProgressSink)]
struct Watch(Arc<Mutex<Outcome>>);

impl IFileOperationProgressSink_Impl for Watch_Impl {
    fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> windows::core::Result<()> {
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 != 0 {
            return Ok(());
        }
        // It would be deleted for good.
        self.0.lock().unwrap().refused = true;
        Err(E_ABORT.into())
    }

    fn PostDeleteItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        how: HRESULT,
        now: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        let mut outcome = self.0.lock().unwrap();
        if let Err(err) = how.ok() {
            outcome.failed = Some(err);
            return Ok(());
        }
        if let Some(item) = now.as_ref() {
            // SAFETY: the item is alive for the call; its name is read before it is freed, once.
            unsafe {
                let name = item.GetDisplayName(SIGDN_FILESYSPATH)?;
                outcome.went = Some(PathBuf::from(name.to_hstring().to_os_string()));
                CoTaskMemFree(Some(name.0.cast()));
            }
        }
        Ok(())
    }

    fn StartOperations(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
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
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::paths::Written;
    use crate::sys::{put_back, trash};
    use crate::testkit::scratch;
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::Path;

    /// A file and a folder go to the person's bin, each with the note of where it came from, and come back
    /// whole, with nothing left there. One in use stays, and so does what is not there to begin with.
    #[test]
    fn what_goes_to_the_bin_comes_back() {
        let d = scratch::dir("sys_trash");
        std::fs::create_dir(d.join("文件夹")).unwrap();
        for at in ["安装包 (1).exe", "文件夹/in.txt"] {
            std::fs::write(d.join(at), at).unwrap();
        }
        let note = |went: &Path| {
            let name = went.file_name().unwrap().to_str().unwrap();
            went.with_file_name(name.replacen("$R", "$I", 1))
        };
        for name in ["安装包 (1).exe", "文件夹"] {
            let at = d.join(name);
            let went = trash(&at).unwrap();
            assert!(!at.exists() && went.exists() && went.written().contains("$Recycle.Bin"), "{went:?}");
            assert!(note(&went).is_file());
            put_back(&went, &at).unwrap();
            assert!(at.exists() && !went.exists() && !note(&went).exists());
        }
        for at in ["安装包 (1).exe", "文件夹/in.txt"] {
            assert_eq!(std::fs::read_to_string(d.join(at)).unwrap(), at);
        }
        let held = d.join("held.txt");
        std::fs::write(&held, "kept").unwrap();
        let open = std::fs::OpenOptions::new().read(true).share_mode(1).open(&held).unwrap();
        assert!(trash(&held).unwrap_err().to_string().contains("正被别的程序使用"));
        drop(open);
        assert_eq!(std::fs::read_to_string(&held).unwrap(), "kept");
        assert!(trash(&d.join("missing")).is_err());
    }

    /// The person's folder with a file open in it keeps its name and all it has, and leaves nothing beside it.
    /// One let go while it is waited for goes.
    #[test]
    fn a_folder_in_use_stays_whole() {
        let d = scratch::dir("sys_trash_in_use");
        let folder = d.join("照片");
        std::fs::create_dir_all(folder.join("in/deep")).unwrap();
        let files = ["a.txt", "in/deep/open.txt", "z.txt"];
        for at in files {
            std::fs::write(folder.join(at), at).unwrap();
        }
        // As most programs open it: others may write it, and delete it.
        let open = std::fs::File::open(folder.join("in/deep/open.txt")).unwrap();
        assert!(trash(&folder).unwrap_err().to_string().contains("正被别的程序使用"));
        for at in files {
            assert_eq!(std::fs::read_to_string(folder.join(at)).unwrap(), at);
        }
        assert_eq!(std::fs::read_dir(&*d).unwrap().count(), 1);
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(500));
                drop(open);
            });
            let went = trash(&folder).unwrap();
            assert!(!folder.exists() && went.join("in/deep/open.txt").is_file());
            put_back(&went, &folder).unwrap();
        });
    }
}
