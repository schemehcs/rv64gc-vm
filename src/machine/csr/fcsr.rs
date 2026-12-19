use crate::machine::csr::flag::{Field, Flag};

const FFLAGS: Field = Field::from_raw(0x1f);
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
pub const NV_BIT: u8 = 0x10;
const FRM: Field = Field::new(3, 5);
const FCSR: Field = Field::combine(&[FFLAGS, FRM]);

#[derive(Default)]
pub struct Fcsr(u64);

impl Flag for Fcsr {
    fn get(&self) -> u64 {
        self.0
    }

    fn set(&mut self, val: u64) {
        self.0 = val;
    }
}

impl Fcsr {
    pub fn set_fflags(&mut self, val: u64) {
        self.set_field(FFLAGS, val);
    }

    pub fn get_fflags(&self) -> u64 {
        self.get_field(FFLAGS)
    }

    pub fn set_frm(&mut self, val: u64) {
        self.set_field(FRM, val);
    }

    pub fn get_frm(&self) -> u64 {
        self.get_field(FRM)
    }

    pub fn set_fcsr(&mut self, val: u64) {
        self.set_field(FCSR, val);
    }

    pub fn get_fcsr(&self) -> u64 {
        self.get_field(FCSR)
    }

    pub fn accrue_fflags(&mut self, val: u8) {
        self.accrue_field(FFLAGS, val as u64);
    }

    pub fn set_nv(&mut self) {
        self.accrue_fflags(NV_BIT);
    }
}
