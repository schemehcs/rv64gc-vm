mod fcsr;
mod mie;
mod mip;
mod mstatus;
use crate::machine::flag::Field;
use crate::machine::trap::Exception;

use super::mode::Mode;
use thiserror::Error;

use fcsr::Fcsr;
use mie::Mie;
use mip::Mip;
use mstatus::Mstatus;

const MEDELEG: Field = Field::from_raw(0xb1ff);
const MIDELEG: Field = Field::from_raw(0x222);
const INTERRUPT_BIT: u64 = 1 << 63;
const M_VENDOR_ID: u64 = 0;
const M_ARCH_ID: u64 = 0;
const M_IMP_ID: u64 = 0;
const M_HART_ID: u64 = 0;
const COUNT: Field = Field::from_raw(0xffff_ffff);
const PMP: Field = Field::from_raw(0x003f_ffff_ffff_ffff);
const MENV_CFG_ADUE: u64 = 1 << 61;

const INTERRUPT_PRIORITIES: [u64; 7] = [
    1 << 11, // MEI
    1 << 3,  // MSI
    1 << 7,  // MTI
    1 << 9,  // SEI
    1 << 1,  // SSI
    1 << 5,  // STI
    1 << 13, // LCOFI
];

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

const READ_ONLY: Field = Field::new(2, 10);
const READ_ONLY_VAL: u64 = 0b11 << 10;

struct Menvcfg(u64);

impl Default for Menvcfg {
    fn default() -> Self {
        Self(MENV_CFG_ADUE)
    }
}

impl Menvcfg {
    fn get(&self) -> u64 {
        self.0
    }

    fn set(&mut self, val: u64) {
        self.0 = val & MENV_CFG_ADUE;
    }

    fn adue_enabled(&self) -> bool {
        self.0 & MENV_CFG_ADUE != 0
    }
}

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
    pub satp: u64,
    scounteren: u64,
    mcounteren: u64,
    mcountinhibit: u64,
    pmpcfg0: u64,
    pmpcfg2: u64,
    pmpaddr: [u64; 16],
    menvcfg: Menvcfg,
    mcycle: u64,
    minstret: u64,
    skip_mcycle: bool,
    skip_minstret: bool,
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
    pub fn adue_enabled(&self) -> bool {
        self.menvcfg.adue_enabled()
    }

    #[inline]
    fn check_writable(csr: u16) -> bool {
        READ_ONLY.check(csr as u64, READ_ONLY_VAL)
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
        self.read_unchecked(mode, csr)
    }

    fn check_counter_en(&self, mode: Mode, csr: u16) -> bool {
        let bit = 1u64 << (csr & 0x1f);
        match mode {
            Mode::Machine => true,
            Mode::Supervisor => (self.mcounteren & bit) != 0,
            Mode::User => (self.mcounteren & self.scounteren & bit) != 0,
        }
    }

    fn read_unchecked(&self, mode: Mode, csr: u16) -> Result<u64, CsrError> {
        let val = match csr {
            0x001 => {
                if !self.mstatus.is_fp_enabled() {
                    return Err(CsrError::UnknownCsr);
                }
                self.fcsr.get_fflags()
            }
            0x002 => {
                if !self.mstatus.is_fp_enabled() {
                    return Err(CsrError::UnknownCsr);
                }
                self.fcsr.get_frm()
            }
            0x003 => {
                if !self.mstatus.is_fp_enabled() {
                    return Err(CsrError::UnknownCsr);
                }
                self.fcsr.get_fcsr()
            }
            0x100 => self.mstatus.get_sstatus(),
            0x104 => self.mie.get_sie(),
            0x105 => self.stvec,
            0x106 => self.scounteren,
            0x140 => self.sscratch,
            0x141 => self.sepc,
            0x142 => self.scause,
            0x143 => self.stval,
            0x144 => self.mip.get_sip(),
            0x180 => {
                if mode == Mode::Supervisor && self.mstatus.get_tvm() != 0 {
                    return Err(CsrError::InsufficientMode);
                } else {
                    self.satp
                }
            }
            0x300 => self.mstatus.get_mstatus(),
            0x301 => MISA,
            0x302 => self.medeleg,
            0x303 => self.mideleg,
            0x304 => self.mie.get_mie(),
            0x305 => self.mtvec,
            0x306 => self.mcounteren,
            0x30a => self.menvcfg.get(),
            0x320 => self.mcountinhibit,
            0x340 => self.mscratch,
            0x341 => self.mepc,
            0x342 => self.mcause,
            0x343 => self.mtval,
            0x344 => self.mip.get_mip(),
            0x3a0 => self.pmpcfg0,
            0x3a2 => self.pmpcfg2,
            0x3b0..=0x3bf => {
                let offset = (csr - 0x3b0) as usize;
                self.pmpaddr[offset]
            }
            0xb00 => self.mcycle,
            0xb02 => self.minstret,
            0xc00 => {
                if self.check_counter_en(mode, csr) {
                    self.mcycle
                } else {
                    return Err(CsrError::InsufficientMode);
                }
            }
            0xc02 => {
                if self.check_counter_en(mode, csr) {
                    self.minstret
                } else {
                    return Err(CsrError::InsufficientMode);
                }
            }
            0xf11 => M_VENDOR_ID,
            0xf12 => M_ARCH_ID,
            0xf13 => M_IMP_ID,
            0xf14 => M_HART_ID,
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
        let old_val = self.read_unchecked(mode, csr)?;
        self.write_unchecked(mode, csr, val)?;
        Ok(old_val)
    }

    fn write_unchecked(&mut self, mode: Mode, csr: u16, val: u64) -> Result<(), CsrError> {
        match csr {
            0x001 => {
                if !self.mstatus.is_fp_enabled() {
                    return Err(CsrError::UnknownCsr);
                }
                self.fcsr.set_fflags(val);
                self.mstatus.set_fp_dirty();
            }
            0x002 => {
                if !self.mstatus.is_fp_enabled() {
                    return Err(CsrError::UnknownCsr);
                }
                self.fcsr.set_frm(val);
                self.mstatus.set_fp_dirty();
            }
            0x003 => {
                if !self.mstatus.is_fp_enabled() {
                    return Err(CsrError::UnknownCsr);
                }
                self.fcsr.set_fcsr(val);
                self.mstatus.set_fp_dirty();
            }
            0x100 => self.mstatus.set_sstatus(val),
            0x104 => self.mie.set_sie(val),
            0x105 => self.set_stvec(val),
            0x106 => self.scounteren = COUNT.get(val),
            0x140 => self.sscratch = val,
            0x141 => self.set_sepc(val),
            0x142 => self.scause = val,
            0x143 => self.stval = val,
            0x144 => self.mip.set_sip(val),
            0x180 => {
                if mode == Mode::Supervisor && self.mstatus.get_tvm() != 0 {
                    return Err(CsrError::InsufficientMode);
                } else {
                    self.satp = val;
                }
            }
            0x300 => self.mstatus.set_mstatus(val),
            0x301 => (),
            0x302 => self.medeleg = MEDELEG.get(val),
            0x303 => self.mideleg = MIDELEG.get(val),
            0x304 => self.mie.set_mie(val),
            0x306 => self.mcounteren = COUNT.get(val),
            0x30a => self.menvcfg.set(val),
            0x305 => self.set_mtvec(val),
            0x320 => self.mcountinhibit = COUNT.get(val),
            0x340 => self.mscratch = val,
            0x341 => self.set_mepc(val),
            0x342 => self.mcause = val,
            0x343 => self.mtval = val,
            0x344 => self.mip.set_mip(val),
            0x3a0 => self.pmpcfg0 = val,
            0x3a2 => self.pmpcfg2 = val,
            0x3b0..=0x3bf => {
                let offset = (csr - 0x3b0) as usize;
                self.pmpaddr[offset] = PMP.get(val);
            }
            0xb00 => {
                self.mcycle = val;
                self.skip_mcycle = true;
            }
            0xb02 => {
                self.minstret = val;
                self.skip_minstret = true;
            }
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

    pub fn take_exception(&mut self, mode: Mode, pc: u64, except: Exception) -> (Mode, u64) {
        let (cause, tval) = except.context();
        if mode <= Mode::Supervisor && ((self.medeleg >> cause) & 1 == 1) {
            let target_pc = self.strap(true, mode, pc, cause, tval);
            (Mode::Supervisor, target_pc)
        } else {
            let target_pc = self.mtrap(true, mode, pc, cause, tval);
            (Mode::Machine, target_pc)
        }
    }

    fn get_interrupt_cause(ready_bits: u64) -> u64 {
        for priority_bits in INTERRUPT_PRIORITIES {
            if ready_bits & priority_bits != 0 {
                return priority_bits.trailing_zeros() as u64;
            }
        }
        unreachable!("unexpected pending bits input")
    }

    pub fn check_interrupts(&mut self, mode: Mode, pc: u64) -> Option<(Mode, u64)> {
        let mip = self.mip.get_mip();
        let mie = self.mie.get_mie();
        let pending = mip & mie;
        if pending == 0 {
            return None;
        }
        let m_ready = pending & !self.mideleg;
        if m_ready != 0 && (mode < Mode::Machine || self.mstatus.is_mie_enabled()) {
            let cause = Self::get_interrupt_cause(m_ready);
            let target_pc = self.mtrap(false, mode, pc, cause, 0);
            return Some((Mode::Machine, target_pc));
        }
        let s_ready = pending & self.mideleg;
        if s_ready != 0
            && (mode < Mode::Supervisor
                || (mode == Mode::Supervisor && self.mstatus.is_sie_enabled()))
        {
            let cause = Self::get_interrupt_cause(s_ready);
            let target_pc = self.strap(false, mode, pc, cause, 0);
            return Some((Mode::Supervisor, target_pc));
        }
        None
    }

    pub fn set_clint_interrupts(&mut self, msip: bool, mtip: bool) {
        self.mip.set_clint_pending(msip, mtip);
    }

    fn strap(&mut self, is_exception: bool, mode: Mode, pc: u64, cause: u64, tval: u64) -> u64 {
        self.set_sepc(pc);
        self.stval = tval;
        self.mstatus.strap(mode);
        self.set_scause(is_exception, cause);
        self.get_strap_target(is_exception, cause)
    }

    fn set_scause(&mut self, is_exception: bool, cause: u64) {
        if is_exception {
            self.scause = cause & !INTERRUPT_BIT;
        } else {
            self.scause = cause | INTERRUPT_BIT;
        }
    }

    fn set_mcause(&mut self, is_exception: bool, cause: u64) {
        if is_exception {
            self.mcause = cause & !INTERRUPT_BIT;
        } else {
            self.mcause = cause | INTERRUPT_BIT;
        }
    }

    fn get_strap_target(&self, is_exception: bool, cause: u64) -> u64 {
        Self::get_trap_target(is_exception, cause, self.stvec)
    }

    fn get_mtrap_target(&self, is_exception: bool, cause: u64) -> u64 {
        Self::get_trap_target(is_exception, cause, self.mtvec)
    }

    fn get_trap_target(is_exception: bool, cause: u64, tvec: u64) -> u64 {
        let base = tvec & !0x3;
        if is_exception {
            return base;
        }
        let mode = tvec & 0x3;
        if mode == 0 {
            base
        } else if mode == 1 {
            let cause_code = cause & !INTERRUPT_BIT;
            base + cause_code * 4
        } else {
            panic!(
                "unexpected tvec mode:{}, indicates a xtvec setter bug in this emulator",
                mode
            )
        }
    }

    pub fn sret(&mut self, mode: Mode) -> Result<(Mode, u64), CsrError> {
        if mode == Mode::User || (mode == Mode::Supervisor && self.mstatus.get_tsr() != 0) {
            return Err(CsrError::InsufficientMode);
        }
        let mode = self.mstatus.sret();
        let pc = self.sepc;
        Ok((mode, pc))
    }

    fn mtrap(&mut self, is_exception: bool, mode: Mode, pc: u64, cause: u64, tval: u64) -> u64 {
        self.set_mepc(pc);
        self.mtval = tval;
        self.mstatus.mtrap(mode);
        self.set_mcause(is_exception, cause);
        self.get_mtrap_target(is_exception, cause)
    }

    pub fn mret(&mut self, mode: Mode) -> Result<(Mode, u64), CsrError> {
        if mode != Mode::Machine {
            return Err(CsrError::InsufficientMode);
        }
        let mode = self.mstatus.mret();
        let pc = self.mepc;
        Ok((mode, pc))
    }

    pub fn update_cycle(&mut self, trapped: bool) {
        if self.skip_mcycle {
            self.skip_mcycle = false;
        } else if self.mcountinhibit & 1 == 0 {
            self.mcycle = self.mcycle.wrapping_add(1);
        }
        if self.skip_minstret {
            self.skip_minstret = false;
        } else if !trapped && self.mcountinhibit & 0x4 == 0 {
            self.minstret = self.minstret.wrapping_add(1);
        }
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
