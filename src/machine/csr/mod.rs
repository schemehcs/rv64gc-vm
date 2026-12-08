mod mstatus;

use super::mode::Mode;
use thiserror::Error;

use mstatus::Mstatus;

#[derive(Debug, Error)]
pub enum CsrError {
    #[error("invalid mode")]
    InsufficientMode,
    #[error("invalid access")]
    ReadOnly,
    #[error("illegal csr")]
    UnknownCsr,
}

const MISA: u64 = 1 // A
    | 1 << 2 // C
    | 1 << 3 // D
    | 1 << 5 // F
    | 1 << 8 // I
    | 1 << 12 // M
    | 1 << 18 // S
    | 1 << 20 // U
    | 0b10 << 62; // 64 Arch

const READ_ONLY: u16 = 0b11 << 10;

#[derive(Default)]
pub struct CsrFile {
    mstatus: Mstatus,
    mtvec: u64,
    mepc: u64,
    mcause: u64,
    mtval: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum CsrOp {
    Read,
    Write,
    Set,
    Clear,
}

impl CsrFile {
    #[inline]
    fn check_writable(csr: u16) -> bool {
        (csr & READ_ONLY) != READ_ONLY
    }

    #[inline]
    fn check_mode(mode: Mode, csr: u16) -> bool {
        let csr_mode = (csr >> 8 & 0b11) as u8;
        mode as u8 >= csr_mode
    }

    pub fn read(&self, mode: Mode, csr: u16) -> Result<u64, CsrError> {
        if !Self::check_mode(mode, csr) {
            return Err(CsrError::InsufficientMode);
        }
        self.read_unchecked(csr)
    }

    fn read_unchecked(&self, csr: u16) -> Result<u64, CsrError> {
        let val = match csr {
            0x300 => self.mstatus.read_mstatus(),
            0x301 => MISA,
            0x305 => self.mtvec,
            0x341 => self.mepc,
            0x342 => self.mcause,
            0x343 => self.mtval,
            _ => return Err(CsrError::UnknownCsr),
        };
        Ok(val)
    }

    pub fn write(&mut self, mode: Mode, csr: u16, val: u64) -> Result<u64, CsrError> {
        if !Self::check_writable(csr) {
            return Err(CsrError::ReadOnly);
        }
        if !Self::check_mode(mode, csr) {
            return Err(CsrError::InsufficientMode);
        }
        let old_val = self.read_unchecked(csr)?;
        self.write_unchecked(csr, val)?;
        Ok(old_val)
    }

    fn write_unchecked(&mut self, csr: u16, val: u64) -> Result<(), CsrError> {
        match csr {
            0x300 => self.mstatus.write_mstatus(val),
            0x301 => (),
            0x305 => self.mtvec = val,
            0x341 => self.mepc = val,
            0x342 => self.mcause = val,
            0x343 => self.mtval = val,
            _ => return Err(CsrError::UnknownCsr),
        };
        Ok(())
    }

    pub fn set(&mut self, mode: Mode, csr: u16, val: u64) -> Result<u64, CsrError> {
        let old_val = self.read(mode, csr)?;
        let new_val = old_val | val;
        self.write(mode, csr, new_val)
    }

    pub fn clear(&mut self, mode: Mode, csr: u16, val: u64) -> Result<u64, CsrError> {
        let old_val = self.read(mode, csr)?;
        let new_val = old_val & !val;
        self.write(mode, csr, new_val)
    }

    pub fn dispatch(&mut self, op: CsrOp, mode: Mode, csr: u16, val: u64) -> Result<u64, CsrError> {
        match op {
            CsrOp::Read => self.read(mode, csr),
            CsrOp::Write => self.write(mode, csr, val),
            CsrOp::Set => self.set(mode, csr, val),
            CsrOp::Clear => self.clear(mode, csr, val),
        }
    }
}
