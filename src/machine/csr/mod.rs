mod fcsr;
mod mstatus;

use super::mode::Mode;
use thiserror::Error;

use fcsr::Fcsr;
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
    fcsr: Fcsr,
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
            0x001 => {
                if !self.is_fp_enabled() {
                    return Err(CsrError::UnknownCsr);
                }
                self.fcsr.read_fflags()
            }
            0x002 => {
                if !self.is_fp_enabled() {
                    return Err(CsrError::UnknownCsr);
                }
                self.fcsr.read_frm()
            }
            0x003 => {
                if !self.is_fp_enabled() {
                    return Err(CsrError::UnknownCsr);
                }
                self.fcsr.read_fcsr()
            }
            0x100 => self.mstatus.read_sstatus(),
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
            0x001 => {
                if !self.is_fp_enabled() {
                    return Err(CsrError::UnknownCsr);
                }
                self.fcsr.write_fflags(val);
                self.set_fp_dirty();
            }
            0x002 => {
                if !self.is_fp_enabled() {
                    return Err(CsrError::UnknownCsr);
                }
                self.fcsr.write_frm(val);
                self.set_fp_dirty();
            }
            0x003 => {
                if !self.is_fp_enabled() {
                    return Err(CsrError::UnknownCsr);
                }
                self.fcsr.write_fcsr(val);
                self.set_fp_dirty();
            }
            0x100 => self.mstatus.write_sstatus(val),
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

    pub fn is_fp_enabled(&self) -> bool {
        self.mstatus.is_fp_enabled()
    }

    pub fn set_fp_dirty(&mut self) {
        self.mstatus.set_fp_dirty();
    }

    pub fn read_frm(&self) -> u64 {
        self.fcsr.read_frm()
    }

    pub fn accrue_fflags(&mut self, flags: u8) {
        let old_fflags = self.fcsr.read_fflags();
        let new_flags = old_fflags | (flags as u64);
        self.fcsr.write_fflags(new_flags);
        self.set_fp_dirty();
    }
}

#[cfg(test)]
mod tests {
    use super::{CsrFile, CsrOp};
    use crate::machine::mode::Mode;

    #[test]
    fn sstatus_reads_and_writes_supervisor_status_fields() {
        let mut csrs = CsrFile::default();
        let written = (1 << 13) | (1 << 1) | (1 << 3) | (1 << 11);

        csrs.dispatch(CsrOp::Write, Mode::Supervisor, 0x100, written)
            .unwrap();

        let sstatus = csrs.read(Mode::Supervisor, 0x100).unwrap();
        assert_eq!(sstatus & ((0b11 << 13) | (1 << 1)), (1 << 13) | (1 << 1));
        assert_eq!(sstatus & ((1 << 3) | (0b11 << 11)), 0);

        let mstatus = csrs.read(Mode::Machine, 0x300).unwrap();
        assert_eq!(mstatus & ((0b11 << 13) | (1 << 1)), (1 << 13) | (1 << 1));
    }
}
