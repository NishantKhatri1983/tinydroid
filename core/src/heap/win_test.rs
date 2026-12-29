//! Standalone Windows core tests do not link the host's mmap and madvise.
//! Reserve the object heap up front and commit regions as map_run adds them.
use super::{Heap, RESERVE, RSIZE};

const MEM_COMMIT: u32 = 0x1000;
const MEM_RESERVE: u32 = 0x2000;
const MEM_DECOMMIT: u32 = 0x4000;
const MEM_RELEASE: u32 = 0x8000;
const PAGE_READWRITE: u32 = 4;

#[link(name = "kernel32")]
extern "system" {
    fn VirtualAlloc(addr: usize, len: usize, mode: u32, protect: u32) -> usize;
    fn VirtualFree(addr: usize, len: usize, mode: u32) -> i32;
}

pub(super) unsafe fn commit(addr: *mut u8, len: usize) {
    let p = VirtualAlloc(addr as usize, len, MEM_COMMIT, PAGE_READWRITE) as *mut u8;
    assert_eq!(p, addr, "commit heap pages: {}", std::io::Error::last_os_error());
}

pub(super) unsafe fn mmap(_: *mut u8, len: usize, _: i32, _: i32, _: i32, _: i64) -> *mut u8 {
    let p = VirtualAlloc(0, len, MEM_RESERVE, PAGE_READWRITE) as *mut u8;
    assert!(!p.is_null(), "reserve heap: {}", std::io::Error::last_os_error());
    // Heap::new initializes region zero itself and may use any of the side tables.
    commit(p, if len == RESERVE { RSIZE as usize } else { len });
    p
}

pub(super) unsafe fn madvise(addr: *mut u8, len: usize, advice: i32) -> i32 {
    if advice == 4 && len != 0 {
        // DONTNEED promises zero-filled pages on the next read. MEM_RESET does not.
        assert_ne!(VirtualFree(addr as usize, len, MEM_DECOMMIT), 0);
        commit(addr, len);
    }
    0
}

impl Drop for Heap {
    fn drop(&mut self) {
        unsafe {
            VirtualFree(self.cards as usize, 0, MEM_RELEASE);
            VirtualFree(self.base, 0, MEM_RELEASE);
        }
    }
}

#[test]
fn discarded_regions_come_back_zeroed() {
    let mut h = Heap::new();
    let i = h.take_run(2);
    let p = h.ptr(i << super::RSHIFT);
    unsafe { p.write_bytes(0xab, 2 * RSIZE as usize) };
    h.give_back(i);
    unsafe {
        assert_eq!(p.read(), 0);
        assert_eq!(p.add(RSIZE as usize - 1).read(), 0);
        assert_eq!(p.add(RSIZE as usize).read(), 0xab);
    }
}
