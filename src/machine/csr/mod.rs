mod fcsr;
mod flag;
mod mie;
mod mip;
mod mstatus;

use crate::machine::trap::Trap;

use super::mode::Mode;
use thiserror::Error;

use fcsr::Fcsr;
use mie::Mie;
use mip::Mip;
use mstatus::Mstatus;

pub const MEDELEG: u64 = 0xb1ff;
pub const MIDELEG: u64 = 0x222;
pub const CAUSE_MSB: u64 = 1 << 63;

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
    pub fcsr: Fcsr,
    pub mstatus: Mstatus, // mstatus & status
    medeleg: u64,
    mideleg: u64,
    mie: Mie, // mie & sie
    mtvec: u64,
    stvec: u64,
    mscratch: u64,
    sscratch: u64,
    mepc: u64,
    sepc: u64,
    mcause: u64,
    scause: u64,
    mtval: u64,
    stval: u64,
    mip: Mip, // mip & sip
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum CsrOp {
    Read,
    Write,
    Set,
    Clear,
}

fn xtvec_val(old_val: u64, val: u64) -> u64 {
    if val & 0x3 < 2 {
        val
    } else {
        (old_val & 0x3) | (val & !0x3)
    }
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
                if !self.mstatus.is_fp_enabled() {
                    return Err(CsrError::UnknownCsr);
                }
                self.fcsr.read_fflags()
            }
            0x002 => {
                if !self.mstatus.is_fp_enabled() {
                    return Err(CsrError::UnknownCsr);
                }
                self.fcsr.read_frm()
            }
            0x003 => {
                if !self.mstatus.is_fp_enabled() {
                    return Err(CsrError::UnknownCsr);
                }
                self.fcsr.read_fcsr()
            }
            0x100 => self.mstatus.read_sstatus(),
            0x104 => self.mie.read_sie(),
            0x105 => self.stvec,
            0x140 => self.sscratch,
            0x141 => self.sepc,
            0x142 => self.scause,
            0x143 => self.stval,
            0x144 => self.mip.read_sip(),
            0x300 => self.mstatus.read_mstatus(),
            0x301 => MISA,
            0x302 => self.medeleg,
            0x303 => self.mideleg,
            0x304 => self.mie.read_mie(),
            0x305 => self.mtvec,
            0x340 => self.mscratch,
            0x341 => self.mepc,
            0x342 => self.mcause,
            0x343 => self.mtval,
            0x344 => self.mip.read_mip(),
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
                if !self.mstatus.is_fp_enabled() {
                    return Err(CsrError::UnknownCsr);
                }
                self.fcsr.write_fflags(val);
                self.mstatus.set_fp_dirty();
            }
            0x002 => {
                if !self.mstatus.is_fp_enabled() {
                    return Err(CsrError::UnknownCsr);
                }
                self.fcsr.write_frm(val);
                self.mstatus.set_fp_dirty();
            }
            0x003 => {
                if !self.mstatus.is_fp_enabled() {
                    return Err(CsrError::UnknownCsr);
                }
                self.fcsr.write_fcsr(val);
                self.mstatus.set_fp_dirty();
            }
            0x100 => self.mstatus.write_sstatus(val),
            0x104 => self.mie.write_sie(val),
            0x105 => self.set_stvec(val),
            0x140 => self.sscratch = val,
            0x141 => self.set_sepc(val),
            0x142 => self.scause = val,
            0x143 => self.stval = val,
            0x144 => self.mip.write_sip(val),
            0x300 => self.mstatus.write_mstatus(val),
            0x301 => (),
            0x302 => self.medeleg = val & MEDELEG,
            0x303 => self.mideleg = val & MIDELEG,
            0x304 => self.mie.write_mie(val),
            0x305 => self.set_mtvec(val),
            0x340 => self.mscratch = val,
            0x341 => self.set_mepc(val),
            0x342 => self.mcause = val,
            0x343 => self.mtval = val,
            0x344 => self.mip.write_mip(val),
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

    pub fn trap(&mut self, mode: Mode, pc: u64, trap: Trap) -> (Mode, u64) {
        let (cause, tval) = trap.context();
        if mode <= Mode::Supervisor && ((self.medeleg >> cause) & 1 == 1) {
            let pc = self.strap(mode, pc, cause, tval);
            (Mode::Supervisor, pc)
        } else {
            let pc = self.mtrap(mode, pc, cause, tval);
            (Mode::Machine, pc)
        }
    }

    fn strap(&mut self, mode: Mode, pc: u64, cause: u64, tval: u64) -> u64 {
        self.set_sepc(pc);
        self.scause = cause & !CAUSE_MSB;
        self.stval = tval;
        self.mstatus.strap(mode);
        self.stvec & !0x3
    }

    pub fn sret(&mut self, mode: Mode) -> Result<(Mode, u64), CsrError> {
        if mode == Mode::User || (mode == Mode::Supervisor && self.mstatus.get_tsr() != 0) {
            return Err(CsrError::InsufficientMode);
        }
        let mode = self.mstatus.sret();
        let pc = self.sepc;
        Ok((mode, pc))
    }

    fn mtrap(&mut self, mode: Mode, pc: u64, cause: u64, tval: u64) -> u64 {
        self.set_mepc(pc);
        self.mcause = cause & !CAUSE_MSB;
        self.mtval = tval;
        self.mstatus.mtrap(mode);
        self.mtvec & !0x3
    }

    pub fn mret(&mut self, mode: Mode) -> Result<(Mode, u64), CsrError> {
        if mode != Mode::Machine {
            return Err(CsrError::InsufficientMode);
        }
        let mode = self.mstatus.mret();
        let pc = self.mepc;
        Ok((mode, pc))
    }

    fn set_stvec(&mut self, val: u64) {
        self.stvec = xtvec_val(self.stvec, val);
    }

    fn set_mtvec(&mut self, val: u64) {
        self.mtvec = xtvec_val(self.mtvec, val);
    }

    fn set_mepc(&mut self, val: u64) {
        self.mepc = val & !0b1;
    }

    fn set_sepc(&mut self, val: u64) {
        self.sepc = val & !0b1;
    }

}
