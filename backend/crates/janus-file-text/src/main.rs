//! `janus-file-text`: takes the text out of one file for the service, which starts it beside itself
//! (`janus_file_text::read`) with the file as its stdin. See `janus_file_text::helper`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The system's allocator up to `MOST` bytes at a time. A small file can unpack to more than the
/// computer has; past this the program ends, and the file counts as one that can't be read.
struct Capped(AtomicUsize);

const MOST: usize = 1 << 30;

// SAFETY: every call goes on to `System` with the layout it came with, or gives null, which is how
// an allocator says there is no memory.
unsafe impl GlobalAlloc for Capped {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if self.0.fetch_add(layout.size(), Ordering::Relaxed) > MOST - layout.size().min(MOST) {
            self.0.fetch_sub(layout.size(), Ordering::Relaxed);
            return std::ptr::null_mut();
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        self.0.fetch_sub(layout.size(), Ordering::Relaxed);
        unsafe { System.dealloc(at, layout) }
    }
}

#[global_allocator]
static MEMORY: Capped = Capped(AtomicUsize::new(0));

fn main() {
    std::process::exit(janus_file_text::helper())
}
