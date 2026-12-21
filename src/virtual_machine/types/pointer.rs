use bincode::de::{BorrowDecode, BorrowDecoder, Decode, Decoder};
use bincode::enc::{Encode, Encoder};
use bincode::error::{DecodeError, EncodeError};
use std::alloc::{Layout, alloc, alloc_zeroed};
use std::ffi::{c_char, c_void};
use std::{fmt, ptr};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AllocKind {
    /// Allocated with `std::alloc::alloc` / `alloc_zeroed` and this exact `Layout`.
    RustAlloc(Layout),
    /// Allocated with `CString::into_raw` (must be reclaimed with `CString::from_raw`).
    CString,
    /// Borrowed from C/FFI or null; do not free with Rust's `dealloc`.
    External,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CPointer {
    pub ptr: *mut c_void,
    pub kind: AllocKind,
}

impl PartialOrd for CPointer {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.ptr.cmp(&other.ptr))
    }
}

impl From<*const c_void> for CPointer {
    fn from(value: *const c_void) -> Self {
        CPointer::from_raw(value.cast_mut())
    }
}

impl CPointer {
    pub fn from_raw(ptr: *mut c_void) -> Self {
        Self {
            ptr,
            kind: AllocKind::External,
        }
    }

    pub fn from_cstr(ptr: *mut c_char) -> Self {
        Self {
            ptr: ptr.cast(),
            kind: AllocKind::CString,
        }
    }

    pub fn write_new<T: Copy>(value: T) -> Self {
        let layout = Layout::new::<T>();
        let ptr = if layout.size() == 0 {
            ptr::null_mut()
        } else {
            unsafe {
                let p = alloc(layout);
                p.cast::<T>().write(value);
                p.cast()
            }
        };
        Self {
            ptr,
            kind: AllocKind::RustAlloc(layout),
        }
    }

    pub fn alloc_layout(layout: Layout, zeroed: bool) -> Self {
        let ptr = if layout.size() == 0 {
            ptr::null_mut()
        } else {
            unsafe {
                if zeroed {
                    alloc_zeroed(layout).cast()
                } else {
                    alloc(layout).cast()
                }
            }
        };
        Self {
            ptr,
            kind: AllocKind::RustAlloc(layout),
        }
    }

    pub fn read<T: Copy>(&self) -> T {
        unsafe { self.ptr.cast::<T>().read() }
    }

    pub fn free(&self) {
        if self.ptr.is_null() {
            return;
        }
        match self.kind {
            AllocKind::RustAlloc(layout) if layout.size() > 0 => unsafe {
                std::alloc::dealloc(self.ptr.cast(), layout);
            },
            AllocKind::RustAlloc(_) => {}
            AllocKind::CString => unsafe {
                drop(std::ffi::CString::from_raw(self.ptr.cast()));
            },
            AllocKind::External => {}
        }
    }
}

impl fmt::Display for CPointer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.ptr.is_null() {
            write!(f, "<null pointer>")
        } else {
            write!(f, "<pointer {:p}>", self.ptr)
        }
    }
}

// 1. Refuse to serialize a live memory address (or encode a null marker)
impl Encode for CPointer {
    fn encode<E: Encoder>(&self, _encoder: &mut E) -> Result<(), EncodeError> {
        Err(EncodeError::Other("Cannot serialize a raw C pointer"))
    }
}

// 2. Always decode as a safe null pointer (if ever reached)
impl<Context> Decode<Context> for CPointer {
    fn decode<D: Decoder<Context = Context>>(_decoder: &mut D) -> Result<Self, DecodeError> {
        Ok(CPointer::from_raw(ptr::null_mut()))
    }
}

// Required by #[derive(Decode)] on enums in bincode 2
impl<'de, Context> BorrowDecode<'de, Context> for CPointer {
    fn borrow_decode<D: BorrowDecoder<'de, Context = Context>>(
        _decoder: &mut D,
    ) -> Result<Self, DecodeError> {
        Ok(CPointer::from_raw(ptr::null_mut()))
    }
}
