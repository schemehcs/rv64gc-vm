use softfloat_pure::{float32_t, float64_t};

use crate::machine::ir::regular::FpIr;

#[derive(Default)]
pub struct FpRegisterFile {
    file: [u64; 32],
}

impl FpRegisterFile {
    // readers
    pub fn read_single_bits(&self, rs: u8) -> u32 {
        let bits = self.read_bits(rs);
        if bits & FpIr::SINGLE_BIT_MASK != FpIr::SINGLE_BIT_MASK {
            FpIr::QUIET_NAN
        } else {
            bits as u32
        }
    }

    pub fn read_bits(&self, rs: u8) -> u64 {
        self.file[rs as usize]
    }

    pub fn read_single(&self, rs: u8) -> float32_t {
        float32_t::from_bits(self.read_single_bits(rs))
    }

    pub fn read(&self, rs: u8) -> float64_t {
        float64_t::from_bits(self.read_bits(rs))
    }

    pub fn write_single_bits(&mut self, rd: u8, rd_val: u32) {
        self.write_bits(rd, rd_val as u64 | FpIr::SINGLE_BIT_MASK);
    }

    pub fn write_bits(&mut self, rd: u8, rd_val: u64) {
        self.file[rd as usize] = rd_val;
    }

    pub fn write_single(&mut self, rd: u8, rd_val: float32_t) {
        self.write_single_bits(rd, rd_val.to_bits());
    }

    // writers
    pub fn write(&mut self, rd: u8, rd_val: float64_t) {
        self.write_bits(rd, rd_val.to_bits());
    }
}
