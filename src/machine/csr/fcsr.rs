pub const FFLAGS: u64 = 0x1f;
/*
/// Inexact
pub const NX: u8 = 0x1;
/// Underflow
pub const UF: u8 = 0x2;
/// Overflow
pub const OF: u8 = 0x4;
/// Divide by zero
pub const DZ: u8 = 0x8;
*/
/// Invalid operation
pub const NV: u8 = 0x10;


pub const FRM_OFFSET: u8 = 5;

pub const FRM: u64 = 0x7 << FRM_OFFSET;

pub const FCSR: u64 = FFLAGS | FRM;

pub struct Fcsr(u64);

impl Default for Fcsr {
    fn default() -> Self {
        Fcsr(0)
    }
}

impl Fcsr {
    pub fn write_fflags(&mut self, val: u64) {
        let new_fflags = val & FFLAGS;
        self.0 = (self.0 & !FFLAGS) | new_fflags;
    }

    pub fn read_fflags(&self) -> u64 {
        self.0 & FFLAGS
    }

    pub fn write_frm(&mut self, val: u64) {
        let new_frm = (val << FRM_OFFSET) & FRM;
        self.0 = (self.0 & !FRM) | new_frm;
    }

    pub fn read_frm(&self) -> u64 {
        (self.0 & FRM) >> FRM_OFFSET
    }

    pub fn write_fcsr(&mut self, val: u64) {
        self.0 = val & FCSR;
    }

    pub fn read_fcsr(&self) -> u64 {
        self.0 & FCSR
    }

    pub fn accrue_flags(&mut self, flags: u8) {
        let old_flags = self.read_fflags();
        let new_flags = old_flags | (flags as u64);
        self.write_fflags(new_flags);
    }

    pub fn set_nv(&mut self) {
        self.accrue_flags(NV);
    }
}
