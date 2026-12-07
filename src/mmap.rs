use std::fs::File;
use std::path::Path;
use zime_core::{ByteBuffer, ByteStorage};

/// Lightweight, zero-dependency read-only memory-mapped file owned by `zime-runtime`.
/// Uses native Win32 `CreateFileMappingW` / `MapViewOfFile` on Windows and falls back to
/// owned buffer reading on non-Windows targets.
#[derive(Debug)]
pub struct OsMmapFile {
    #[cfg(windows)]
    _file: File,
    #[cfg(windows)]
    mapping_handle: *mut std::ffi::c_void,
    #[cfg(windows)]
    ptr: *const u8,
    #[cfg(windows)]
    len: usize,

    #[cfg(not(windows))]
    data: Vec<u8>,
}

// Read-only immutable memory mapping is safe to share across threads.
unsafe impl Send for OsMmapFile {}
unsafe impl Sync for OsMmapFile {}

#[cfg(windows)]
mod win32 {
    use std::ffi::c_void;

    pub const PAGE_READONLY: u32 = 0x02;
    pub const FILE_MAP_READ: u32 = 0x0004;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn CreateFileMappingW(
            hFile: *mut c_void,
            lpFileMappingAttributes: *const c_void,
            flProtect: u32,
            dwMaximumSizeHigh: u32,
            dwMaximumSizeLow: u32,
            lpName: *const u16,
        ) -> *mut c_void;

        pub fn MapViewOfFile(
            hFileMappingObject: *mut c_void,
            dwDesiredAccess: u32,
            dwFileOffsetHigh: u32,
            dwFileOffsetLow: u32,
            dwNumberOfBytesToMap: usize,
        ) -> *mut c_void;

        pub fn UnmapViewOfFile(lpBaseAddress: *const c_void) -> i32;
        pub fn CloseHandle(hObject: *mut c_void) -> i32;
    }
}

impl OsMmapFile {
    #[cfg(windows)]
    pub fn open_readonly(path: &Path) -> Result<Self, String> {
        use std::os::windows::io::AsRawHandle;

        let file = File::open(path)
            .map_err(|e| format!("无法打开 mmap 文件 {}: {}", path.display(), e))?;
        let meta = file
            .metadata()
            .map_err(|e| format!("无法读取文件元数据 {}: {}", path.display(), e))?;
        let len = meta.len() as usize;
        if len == 0 {
            return Err(format!("mmap 文件为空: {}", path.display()));
        }

        let handle = file.as_raw_handle();
        let mapping_handle = unsafe {
            win32::CreateFileMappingW(
                handle,
                std::ptr::null(),
                win32::PAGE_READONLY,
                0,
                0,
                std::ptr::null(),
            )
        };
        if mapping_handle.is_null() {
            return Err(format!(
                "CreateFileMappingW 失败 ({}): {}",
                path.display(),
                std::io::Error::last_os_error()
            ));
        }

        let view = unsafe { win32::MapViewOfFile(mapping_handle, win32::FILE_MAP_READ, 0, 0, 0) };
        if view.is_null() {
            let err = std::io::Error::last_os_error();
            unsafe {
                win32::CloseHandle(mapping_handle);
            }
            return Err(format!("MapViewOfFile 失败 ({}): {}", path.display(), err));
        }

        Ok(Self {
            _file: file,
            mapping_handle,
            ptr: view as *const u8,
            len,
        })
    }

    #[cfg(not(windows))]
    pub fn open_readonly(path: &Path) -> Result<Self, String> {
        let data = std::fs::read(path)
            .map_err(|e| format!("无法读取文件 {}: {}", path.display(), e))?;
        if data.is_empty() {
            return Err(format!("文件为空: {}", path.display()));
        }
        Ok(Self { data })
    }
}

impl ByteStorage for OsMmapFile {
    #[inline]
    fn as_bytes(&self) -> &[u8] {
        #[cfg(windows)]
        unsafe {
            std::slice::from_raw_parts(self.ptr, self.len)
        }
        #[cfg(not(windows))]
        {
            &self.data
        }
    }
}

#[cfg(windows)]
impl Drop for OsMmapFile {
    fn drop(&mut self) {
        unsafe {
            if !self.ptr.is_null() {
                win32::UnmapViewOfFile(self.ptr as *const std::ffi::c_void);
            }
            if !self.mapping_handle.is_null() {
                win32::CloseHandle(self.mapping_handle);
            }
        }
    }
}

/// Open a read-only OS memory-mapped file as a zero-copy `zime_core::ByteBuffer`.
pub fn open_readonly_buffer(path: &Path) -> Result<ByteBuffer, String> {
    Ok(ByteBuffer::from_storage(OsMmapFile::open_readonly(path)?))
}
