use std::iter;
use std::slice;

use crate::cpu::{cpu_bail, cpu_killbit};
use crate::syncunsafecell::SyncUnsafeCell;
use crate::{Address, PhyAddress};

mod phy;
pub use phy::*;

mod virt;
pub use virt::*;

// despite all the benchmarks claiming that fxhash + hashbrown wins, for our
// benchmarks fnvhash + hashbrown seems to be the winning combo
mod fastmap64_mem;
use fastmap64_mem::page_insert as mem_insert;
use fastmap64_mem::page_remove as mem_remove;
use fastmap64_mem::{resolve_hva, resolve_hva_checked};

unsafe extern "C-unwind" {
    fn mem_page_changed(gpa: PhyAddress, flush_tlb: bool);
}

pub const fn phy_mask(gpa: PhyAddress) -> PhyAddress {
    gpa & 0x000f_ffff_ffff_ffff
}

#[ctor]
static FAULT: SyncUnsafeCell<Box<dyn FnMut(PhyAddress)>> =
    unsafe { SyncUnsafeCell::new(Box::new(|_| panic!("no missing_page function set"))) };

// split [start, start + sz) at page boundaries, guest pages are not
// necessarily contiguous in host memory
pub(crate) fn chunked(start: Address, sz: usize) -> impl Iterator<Item = (Address, usize)> {
    debug_assert!(start.checked_add(sz as u64).is_some());

    let mut remaining = sz;
    let mut base = start;

    iter::from_fn(move || {
        if remaining == 0 {
            None
        } else {
            let chunk_base = base;

            let chunk_sz = if base as usize + remaining > (base as usize & !0xfff) + 0x1000 {
                ((base & !0xfff) + 0x1000 - base) as usize
            } else {
                remaining
            };

            base += chunk_sz as Address;
            remaining -= chunk_sz;

            Some((chunk_base, chunk_sz))
        }
    })
}

const fn page_off(a: PhyAddress) -> (PhyAddress, usize) {
    (a & !0xfff, a as usize & 0xfff)
}

pub unsafe fn fault(gpa: PhyAddress) {
    unsafe {
        let f = FAULT.0.get();
        (**f)(gpa);
    }
}

unsafe fn insert(gpa: PhyAddress, hva: *mut u8, flush_tlb: bool) {
    unsafe {
        assert_eq!(hva.align_offset(0x1000), 0);

        // bochs may still hold pointers into, or code decoded from, the old page
        if let Some(old) = mem_insert(gpa, hva)
            && old != hva
        {
            mem_page_changed(page_off(gpa).0, flush_tlb);
        }
    }
}

unsafe fn remove(gpa: PhyAddress, flush_tlb: bool) {
    unsafe {
        if mem_remove(gpa).is_some() {
            mem_page_changed(page_off(gpa).0, flush_tlb);
        }
    }
}

/// Map the guest physical page containing `gpa` to the host page `hva`.
///
/// Replacing an existing mapping with a different page flushes the cpu TLBs,
/// see `page_insert_no_flush` to do that once for a batch of pages.
pub unsafe fn page_insert(gpa: PhyAddress, hva: *mut u8) {
    unsafe { insert(gpa, hva, true) }
}

/// Unmap the guest physical page containing `gpa`, flushing the cpu TLBs if
/// it was mapped.
pub unsafe fn page_remove(gpa: PhyAddress) {
    unsafe { remove(gpa, true) }
}

/// `page_insert` without the TLB flush, for replacing many pages at once (e.g.
/// restoring a snapshot into new buffers).
///
/// The cpu TLBs can still hold the old host page, so they must be flushed
/// before the cpu runs again, with `Cpu::set_state` or `Cpu::set_mode`.
pub unsafe fn page_insert_no_flush(gpa: PhyAddress, hva: *mut u8) {
    unsafe { insert(gpa, hva, false) }
}

/// `page_remove` without the TLB flush, see `page_insert_no_flush`.
pub unsafe fn page_remove_no_flush(gpa: PhyAddress) {
    unsafe { remove(gpa, false) }
}

#[unsafe(no_mangle)]
extern "C-unwind" fn mem_guest_to_host(cpu: u32, gpa: PhyAddress, _rw: u32) -> *mut u8 {
    trace!("translating guest phys {:x}...", gpa);

    unsafe { guest_phy_translate(cpu, gpa) }
}

#[unsafe(no_mangle)]
extern "C-unwind" fn mem_read_phy(cpu: u32, gpa: PhyAddress, sz: u32, dst: *mut u8) {
    trace!("mem read {} bytes from phys {:x}...", sz, gpa);

    let sz = sz as usize;

    unsafe {
        let src_ptr = guest_phy_translate(cpu, gpa);
        let src = slice::from_raw_parts(src_ptr, sz);
        let dst = slice::from_raw_parts_mut(dst, sz);

        dst.copy_from_slice(src);
        trace!("mem read {:x?}", src);
    }
}

#[unsafe(no_mangle)]
extern "C-unwind" fn mem_write_phy(cpu: u32, gpa: PhyAddress, sz: u32, src: *const u8) {
    trace!("mem write {} bytes to phys {:x}...", sz, gpa);

    let sz = sz as usize;

    unsafe {
        let dst_ptr = guest_phy_translate(cpu, gpa);
        let dst = slice::from_raw_parts_mut(dst_ptr, sz);
        let src = slice::from_raw_parts(src, sz);

        dst.copy_from_slice(src);
        trace!("mem write {:x?}", src);
    }
}

pub unsafe fn guest_phy_translate(cpu: u32, gpa: PhyAddress) -> *mut u8 {
    unsafe {
        // i think this is needed because bochs will call into this with high bits
        // set?
        let real_gpa = phy_mask(gpa);

        if let Some(hva) = resolve_hva_checked(real_gpa) {
            return hva;
        }

        fault(real_gpa);

        // check to see if our fault handler requested the cpu be killed
        if cpu_killbit(cpu) != 0 {
            cpu_bail(cpu)
        }

        resolve_hva(real_gpa)
    }
}

// this function exists to split translations happening by the emulator and
// those requested by the guest. Emulator translations requests do not have an
// associated cpu and thus cannot be killed by the page fault hook.
pub unsafe fn phy_translate(gpa: PhyAddress) -> *mut u8 {
    unsafe {
        // i think this is needed because bochs will call into this with high bits
        // set?
        let real_gpa = phy_mask(gpa);

        if let Some(hva) = resolve_hva_checked(real_gpa) {
            return hva;
        }

        fault(real_gpa);

        resolve_hva(real_gpa)
    }
}

pub unsafe fn missing_page<T: FnMut(PhyAddress) + 'static>(f: T) {
    unsafe {
        *(FAULT.0.get()) = Box::new(f);
    }
}
