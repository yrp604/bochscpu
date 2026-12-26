use std::error::Error;
use std::fmt;
use std::mem;

use crate::mem::{chunked, phy_mask, phy_read, phy_read_slice, phy_read_u64, phy_write};
use crate::{Address, PhyAddress};

#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash)]
pub enum VirtMemError {
    Pml5eNotPresent,
    Pml4eNotPresent,
    PdpteNotPresent,
    PdeNotPresent,
    PteNotPresent,
}

impl fmt::Display for VirtMemError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self)
    }
}

impl Error for VirtMemError {
    fn description(&self) -> &str {
        "virtual to physical translation error"
    }

    fn cause(&self) -> Option<&dyn Error> {
        None
    }
}

pub fn virt_read_u64(cr3: PhyAddress, gva: Address) -> u64 {
    let mut buf = [0; mem::size_of::<u64>()];
    virt_read_slice(cr3, gva, &mut buf);
    u64::from_le_bytes(buf)
}

pub fn virt_read_u32(cr3: PhyAddress, gva: Address) -> u32 {
    let mut buf = [0; mem::size_of::<u32>()];
    virt_read_slice(cr3, gva, &mut buf);
    u32::from_le_bytes(buf)
}

pub fn virt_read_u16(cr3: PhyAddress, gva: Address) -> u16 {
    let mut buf = [0; mem::size_of::<u16>()];
    virt_read_slice(cr3, gva, &mut buf);
    u16::from_le_bytes(buf)
}

pub fn virt_read_u8(cr3: PhyAddress, gva: Address) -> u8 {
    let mut buf = [0; mem::size_of::<u8>()];
    virt_read_slice(cr3, gva, &mut buf);
    u8::from_le_bytes(buf)
}

pub fn virt_read(cr3: PhyAddress, gva: Address, buf: &mut Vec<u8>, sz: usize) {
    virt_read_checked(cr3, gva, buf, sz).unwrap()
}

pub fn virt_read_checked(
    cr3: PhyAddress,
    gva: Address,
    buf: &mut Vec<u8>,
    sz: usize,
) -> Result<(), VirtMemError> {
    debug_assert!(gva.checked_add(sz as u64).is_some());

    let len = buf.len();
    buf.reserve(sz);

    // append each chunk with phy_read: making a slice of the spare capacity
    // to read into would be undefined behaviour, and zero filling it first
    // costs a second pass over the buffer
    for (start, n) in chunked(gva, sz) {
        let gpa = match virt_translate_checked(cr3, start) {
            Ok(gpa) => gpa,
            Err(e) => {
                // roll the length back to the original
                buf.truncate(len);
                return Err(e);
            }
        };

        phy_read(gpa, buf, n);
    }

    Ok(())
}

pub fn virt_read_slice(cr3: PhyAddress, gva: Address, buf: &mut [u8]) {
    virt_read_slice_checked(cr3, gva, buf).unwrap()
}

pub fn virt_read_slice_checked(
    cr3: PhyAddress,
    gva: Address,
    buf: &mut [u8],
) -> Result<(), VirtMemError> {
    Paging::new(PagingMode::Level4, cr3).read(gva, buf)
}

pub fn virt_write(cr3: PhyAddress, gva: Address, buf: &[u8]) {
    virt_write_checked(cr3, gva, buf).unwrap()
}

pub fn virt_write_checked(cr3: PhyAddress, gva: Address, buf: &[u8]) -> Result<(), VirtMemError> {
    Paging::new(PagingMode::Level4, cr3).write(gva, buf)
}

pub fn virt_translate(cr3: PhyAddress, gva: Address) -> PhyAddress {
    virt_translate_checked(cr3, gva).unwrap()
}

/// Translate with 4-level long mode paging, see `Paging` for the other modes
pub fn virt_translate_checked(cr3: PhyAddress, gva: Address) -> Result<PhyAddress, VirtMemError> {
    Paging::new(PagingMode::Level4, cr3).translate(gva)
}

/// How the guest translates linear addresses
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash)]
pub enum PagingMode {
    /// CR0.PG clear, linear addresses are physical
    Disabled,
    /// 32-bit paging, with 4MB pages if pse (CR4.PSE) is set
    Bits32 { pse: bool },
    /// PAE paging outside long mode
    Pae,
    /// 4-level long mode paging
    Level4,
    /// 5-level long mode paging (CR4.LA57)
    Level5,
}

impl PagingMode {
    /// The paging mode for these CR0, CR4 and EFER values
    pub fn from_regs(cr0: u32, cr4: u64, efer: u32) -> Self {
        const CR0_PG: u32 = 1 << 31;
        const CR4_PSE: u64 = 1 << 4;
        const CR4_PAE: u64 = 1 << 5;
        const CR4_LA57: u64 = 1 << 12;
        const EFER_LMA: u32 = 1 << 10;

        if cr0 & CR0_PG == 0 {
            PagingMode::Disabled
        } else if cr4 & CR4_PAE == 0 {
            PagingMode::Bits32 {
                pse: cr4 & CR4_PSE != 0,
            }
        } else if efer & EFER_LMA == 0 {
            PagingMode::Pae
        } else if cr4 & CR4_LA57 != 0 {
            PagingMode::Level5
        } else {
            PagingMode::Level4
        }
    }
}

/// A guest address space: the paging mode and the cr3 to translate with.
/// `Cpu::paging` returns the cpu's current one
///
/// Only the present bits are checked, not permissions or reserved bits. PAE
/// PDPTEs are read from memory, where the cpu uses the copies it loaded on
/// the last cr3 write
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash)]
pub struct Paging {
    pub mode: PagingMode,
    pub cr3: PhyAddress,
}

impl Paging {
    pub const fn new(mode: PagingMode, cr3: PhyAddress) -> Self {
        Self { mode, cr3 }
    }

    pub fn translate(&self, gva: Address) -> Result<PhyAddress, VirtMemError> {
        match self.mode {
            PagingMode::Disabled => Ok(gva & 0xffff_ffff),
            PagingMode::Bits32 { pse } => translate_32(self.cr3, gva & 0xffff_ffff, pse),
            PagingMode::Pae => {
                let gva = gva & 0xffff_ffff;
                let pdpte = phy_read_u64((self.cr3 & 0xffff_ffe0) + (gva >> 30) * 8);
                if pdpte & 1 == 0 {
                    return Err(VirtMemError::PdpteNotPresent);
                }
                walk(pdpte, gva, 2)
            }
            PagingMode::Level4 => walk(self.cr3, gva, 4),
            PagingMode::Level5 => walk(self.cr3, gva, 5),
        }
    }

    pub fn read(&self, gva: Address, buf: &mut [u8]) -> Result<(), VirtMemError> {
        debug_assert!(gva.checked_add(buf.len() as u64).is_some());

        let mut off = 0;

        for (start, sz) in chunked(gva, buf.len()) {
            let gpa = self.translate(start)?;
            phy_read_slice(gpa, &mut buf[off..off + sz]);
            off += sz;
        }

        Ok(())
    }

    pub fn write(&self, gva: Address, buf: &[u8]) -> Result<(), VirtMemError> {
        debug_assert!(gva.checked_add(buf.len() as u64).is_some());

        let mut off = 0;

        for (start, sz) in chunked(gva, buf.len()) {
            let gpa = self.translate(start)?;
            phy_write(gpa, &buf[off..off + sz]);
            off += sz;
        }

        Ok(())
    }
}

// walk `levels` levels of 64-bit entries, starting at the table `top` points
// to (cr3, or a PAE PDPTE). Level 1 is the page table
fn walk(top: u64, gva: Address, levels: u32) -> Result<PhyAddress, VirtMemError> {
    let mut table = phy_mask(top) & !0xfff;

    for level in (1..=levels).rev() {
        let shift = 12 + 9 * (level - 1);
        let entry = phy_read_u64(table + ((gva >> shift) & 0x1ff) * 8);

        if entry & 1 == 0 {
            return Err(match level {
                5 => VirtMemError::Pml5eNotPresent,
                4 => VirtMemError::Pml4eNotPresent,
                3 => VirtMemError::PdpteNotPresent,
                2 => VirtMemError::PdeNotPresent,
                _ => VirtMemError::PteNotPresent,
            });
        }

        // PS in a PDPTE (1GB) or PDE (2MB) maps a large page
        if level == 1 || ((level == 2 || level == 3) && entry & 1 << 7 != 0) {
            let page_mask = (1 << shift) - 1;
            return Ok((phy_mask(entry) & !page_mask) + (gva & page_mask));
        }

        table = phy_mask(entry) & !0xfff;
    }

    unreachable!("paging walk without a page table level")
}

fn translate_32(cr3: PhyAddress, gva: Address, pse: bool) -> Result<PhyAddress, VirtMemError> {
    let pde = phy_read_u32((cr3 & 0xffff_f000) + (gva >> 22) * 4);

    if pde & 1 == 0 {
        return Err(VirtMemError::PdeNotPresent);
    }

    // 4MB page, PDE bits 21:13 are physical address bits 40:32 (PSE-36)
    if pse && pde & 1 << 7 != 0 {
        let base = (pde & 0xffc0_0000) | (pde & 0x003f_e000) << 19;
        return Ok(base + (gva & 0x3f_ffff));
    }

    let pte = phy_read_u32((pde & 0xffff_f000) + ((gva >> 12) & 0x3ff) * 4);

    if pte & 1 == 0 {
        return Err(VirtMemError::PteNotPresent);
    }

    Ok((pte & 0xffff_f000) + (gva & 0xfff))
}

fn phy_read_u32(gpa: PhyAddress) -> u64 {
    let mut buf = [0; mem::size_of::<u32>()];
    phy_read_slice(gpa, &mut buf);
    u32::from_le_bytes(buf) as u64
}
