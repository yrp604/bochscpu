use std::mem;
use std::slice;

use crate::PhyAddress;
use crate::mem::{chunked, phy_translate};

pub fn phy_read_u64(gpa: PhyAddress) -> u64 {
    let mut buf = [0; mem::size_of::<u64>()];
    phy_read_slice(gpa, &mut buf);
    u64::from_le_bytes(buf)
}

pub fn phy_read_slice(gpa: PhyAddress, buf: &mut [u8]) {
    let mut off = 0;

    for (start, sz) in chunked(gpa, buf.len()) {
        let src = unsafe { slice::from_raw_parts(phy_translate(start), sz) };
        buf[off..off + sz].copy_from_slice(src);
        off += sz;
    }
}

pub fn phy_read(gpa: PhyAddress, buf: &mut Vec<u8>, sz: usize) {
    // append straight from guest memory rather than zero filling the new
    // space and copying over it, which costs a second pass over the buffer
    buf.reserve(sz);

    for (start, n) in chunked(gpa, sz) {
        let src = unsafe { slice::from_raw_parts(phy_translate(start), n) };
        buf.extend_from_slice(src);
    }
}

pub fn phy_write(gpa: PhyAddress, data: &[u8]) {
    let mut off = 0;

    for (start, sz) in chunked(gpa, data.len()) {
        let dst = unsafe { slice::from_raw_parts_mut(phy_translate(start), sz) };
        dst.copy_from_slice(&data[off..off + sz]);
        off += sz;
    }
}
