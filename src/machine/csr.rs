use super::mode::Mode;
use anyhow::{Result, bail};

const MSTATUS_SIE: u64 = 1 << 1;
const MSTATUS_MIE: u64 = 1 << 3;
const MSTATUS_SPIE: u64 = 1 << 5;
const MSTATUS_MPIE: u64 = 1 << 7;
const MSTATUS_SPP: u64 = 1 << 8;
const MSTATUS_MPP: u64 = 0b11 << 11;
const MSTATUS_MPRV: u64 = 1 << 17;
const MSTATUS_SUM: u64 = 1 << 18;
const MSTATUS_MXR: u64 = 1 << 19;
const MSTATUS_TVM: u64 = 1 << 20;
const MSTATUS_TW: u64 = 1 << 21;
const MSTATUS_TSR: u64 = 1 << 22;
const MSTATUS_UXL_MASK: u64 = 0b11 << 32;
const MSTATUS_SXL: u64 = 0b10 << 34;
const MSTATUS_UXL: u64 = 0b10 << 32;
const MSTATUS_IMPLEMENTED: u64 = MSTATUS_SIE
    | MSTATUS_MIE
    | MSTATUS_SPIE
    | MSTATUS_MPIE
    | MSTATUS_SPP
    | MSTATUS_MPP
    | MSTATUS_MPRV
    | MSTATUS_SUM
    | MSTATUS_MXR
    | MSTATUS_TVM
    | MSTATUS_TW
    | MSTATUS_TSR;
const SSTATUS_MASK: u64 =
    MSTATUS_SIE | MSTATUS_SPIE | MSTATUS_SPP | MSTATUS_SUM | MSTATUS_MXR | MSTATUS_UXL_MASK;
const MISA: u64 = (2 << 62) | (1 << 20) | (1 << 18) | (1 << 12) | (1 << 8) | 1;
const INTERRUPT_MASK: u64 = (1 << 1) | (1 << 3) | (1 << 5) | (1 << 7) | (1 << 9) | (1 << 11);
const SOFTWARE_INTERRUPT_MASK: u64 = (1 << 1) | (1 << 3) | (1 << 5) | (1 << 9);

#[derive(Default)]
pub struct CsrFile {
    mstatus: u64,
    medeleg: u64,
    mideleg: u64,
    mie: u64,
    hardware_interrupts: u64,
    mtvec: u64,
    mcounteren: u64,
    mscratch: u64,
    mepc: u64,
    mcause: u64,
    mtval: u64,
    mip: u64,
    stvec: u64,
    scounteren: u64,
    sscratch: u64,
    sepc: u64,
    scause: u64,
    stval: u64,
    satp: u64,
    mcycle: u64,
    minstret: u64,
}

impl CsrFile {
    fn check_access(mode: Mode, csr: usize, write: bool) -> Result<()> {
        let required_mode = ((csr >> 8) & 0x3) as u8;
        if (mode as u8) < required_mode {
            bail!("CSR {csr:#05x} requires privilege mode {required_mode}");
        }
        if write && (csr >> 10) & 0x3 == 0x3 {
            bail!("CSR {csr:#05x} is read-only");
        }
        Ok(())
    }

    fn check_counter_access(
        mode: Mode,
        csr: usize,
        mcounteren: u64,
        scounteren: u64,
    ) -> Result<()> {
        let bit = csr & 0x1f;
        if mode != Mode::Machine
            && (mcounteren & (1 << bit) == 0
                || (mode == Mode::User && scounteren & (1 << bit) == 0))
        {
            bail!("counter CSR {csr:#05x} is not enabled for this privilege mode");
        }
        Ok(())
    }

    pub fn read(&self, mode: Mode, csr: usize) -> Result<u64> {
        Self::check_access(mode, csr, false)?;
        if (0xc00..=0xc1f).contains(&csr) {
            Self::check_counter_access(mode, csr, self.mcounteren, self.scounteren)?;
        }

        let value = match csr {
            0x100 => (self.mstatus & SSTATUS_MASK) | MSTATUS_UXL,
            0x104 => self.mie & self.mideleg,
            0x105 => self.stvec,
            0x106 => self.scounteren,
            0x140 => self.sscratch,
            0x141 => self.sepc,
            0x142 => self.scause,
            0x143 => self.stval,
            0x144 => (self.mip | self.hardware_interrupts) & self.mideleg,
            0x180 => self.satp,
            0x300 => self.mstatus | MSTATUS_SXL | MSTATUS_UXL,
            0x301 => MISA,
            0x302 => self.medeleg,
            0x303 => self.mideleg,
            0x304 => self.mie,
            0x305 => self.mtvec,
            0x306 => self.mcounteren,
            0x340 => self.mscratch,
            0x341 => self.mepc,
            0x342 => self.mcause,
            0x343 => self.mtval,
            0x344 => self.mip | self.hardware_interrupts,
            0x3a0 | 0x3a2 => 0,
            0x3b0..=0x3bf => 0,
            0xb00 => self.mcycle,
            0xb02 => self.minstret,
            0xc00 => self.mcycle,
            0xc01 => self.mcycle,
            0xc02 => self.minstret,
            0xf11..=0xf13 => 0,
            0xf14 => 0,
            _ => bail!("unsupported CSR {csr:#05x}"),
        };
        Ok(value)
    }

    pub fn write(&mut self, mode: Mode, csr: usize, value: u64) -> Result<u64> {
        Self::check_access(mode, csr, true)?;
        let old = self.read(mode, csr)?;
        match csr {
            0x100 => {
                self.mstatus = (self.mstatus & !SSTATUS_MASK)
                    | (value & (SSTATUS_MASK & !MSTATUS_UXL_MASK))
                    | MSTATUS_UXL;
            }
            0x104 => self.mie = (self.mie & !self.mideleg) | (value & self.mideleg),
            0x105 => self.stvec = Self::sanitize_tvec(value),
            0x106 => self.scounteren = value & 0x7,
            0x140 => self.sscratch = value,
            0x141 => self.sepc = value & !0x3,
            0x142 => self.scause = value,
            0x143 => self.stval = value,
            0x144 => {
                self.mip =
                    (self.mip & !self.mideleg) | (value & self.mideleg & SOFTWARE_INTERRUPT_MASK)
            }
            0x180 => {
                let requested_mode = value >> 60;
                if requested_mode == 0 || requested_mode == 8 {
                    self.satp = value;
                }
            }
            0x300 => {
                let mut new_value = value & MSTATUS_IMPLEMENTED;
                let mpp = new_value & MSTATUS_MPP;
                if Mode::try_from(mpp >> 11).is_err() {
                    new_value &= !MSTATUS_MPP;
                }
                self.mstatus = new_value;
            }
            0x302 => self.medeleg = value,
            0x303 => self.mideleg = value & INTERRUPT_MASK,
            0x304 => self.mie = value & INTERRUPT_MASK,
            0x305 => self.mtvec = Self::sanitize_tvec(value),
            0x306 => self.mcounteren = value & 0x7,
            0x340 => self.mscratch = value,
            0x341 => self.mepc = value & !0x3,
            0x342 => self.mcause = value,
            0x343 => self.mtval = value,
            0x344 => {
                self.mip = (self.mip & !SOFTWARE_INTERRUPT_MASK) | (value & SOFTWARE_INTERRUPT_MASK)
            }
            0x3a0 | 0x3a2 | 0x3b0..=0x3bf => {}
            0xb00 => self.mcycle = value,
            0xb02 => self.minstret = value,
            _ => bail!("CSR {csr:#05x} cannot be written"),
        }
        Ok(old)
    }

    pub fn set(&mut self, mode: Mode, csr: usize, mask: u64) -> Result<u64> {
        let old = self.read(mode, csr)?;
        if mask != 0 {
            self.write(mode, csr, old | mask)?;
        }
        Ok(old)
    }

    pub fn clear(&mut self, mode: Mode, csr: usize, mask: u64) -> Result<u64> {
        let old = self.read(mode, csr)?;
        if mask != 0 {
            self.write(mode, csr, old & !mask)?;
        }
        Ok(old)
    }

    fn sanitize_tvec(value: u64) -> u64 {
        let mode = value & 0x3;
        (value & !0x3) | if mode <= 1 { mode } else { 0 }
    }

    pub fn mstatus(&self) -> u64 {
        self.mstatus
    }

    pub fn satp(&self) -> u64 {
        self.satp
    }

    pub fn set_mstatus(&mut self, value: u64) {
        self.mstatus = value;
    }

    pub fn tick_cycle(&mut self) {
        self.mcycle = self.mcycle.wrapping_add(1);
    }

    pub fn set_hardware_interrupts(&mut self, mask: u64, pending: u64) {
        self.hardware_interrupts =
            (self.hardware_interrupts & !mask) | (pending & mask & INTERRUPT_MASK);
    }

    pub fn pending_interrupt(&self, mode: Mode) -> Option<u64> {
        let pending = self.mie & (self.mip | self.hardware_interrupts);
        for cause in [11, 3, 7, 9, 1, 5] {
            let bit = 1 << cause;
            if pending & bit == 0 {
                continue;
            }
            let delegated = self.mideleg & bit != 0;
            if delegated {
                if mode == Mode::Machine
                    || mode == Mode::Supervisor && self.mstatus & MSTATUS_SIE == 0
                {
                    continue;
                }
            } else if mode == Mode::Machine && self.mstatus & MSTATUS_MIE == 0 {
                continue;
            }
            return Some(cause);
        }
        None
    }

    pub fn cycle(&self) -> u64 {
        self.mcycle
    }

    pub fn retire_instruction(&mut self) {
        self.minstret = self.minstret.wrapping_add(1);
    }

    pub fn mepc(&self) -> u64 {
        self.mepc
    }

    pub fn sepc(&self) -> u64 {
        self.sepc
    }

    pub fn take_exception(
        &mut self,
        from_mode: Mode,
        pc: u64,
        cause: u64,
        value: u64,
    ) -> (Mode, u64) {
        let delegated =
            from_mode != Mode::Machine && cause < 64 && self.medeleg & (1 << cause) != 0;
        if delegated {
            let old_sie = self.mstatus & MSTATUS_SIE;
            self.mstatus = (self.mstatus & !(MSTATUS_SIE | MSTATUS_SPIE | MSTATUS_SPP))
                | (old_sie << 4)
                | if from_mode == Mode::Supervisor {
                    MSTATUS_SPP
                } else {
                    0
                };
            self.sepc = pc & !0x3;
            self.scause = cause;
            self.stval = value;
            (Mode::Supervisor, self.stvec & !0x3)
        } else {
            let old_mie = self.mstatus & MSTATUS_MIE;
            self.mstatus = (self.mstatus & !(MSTATUS_MIE | MSTATUS_MPIE | MSTATUS_MPP))
                | (old_mie << 4)
                | ((from_mode as u64) << 11);
            self.mepc = pc & !0x3;
            self.mcause = cause;
            self.mtval = value;
            (Mode::Machine, self.mtvec & !0x3)
        }
    }

    pub fn take_interrupt(&mut self, from_mode: Mode, pc: u64, cause: u64) -> (Mode, u64) {
        let delegated =
            from_mode != Mode::Machine && cause < 64 && self.mideleg & (1 << cause) != 0;
        if delegated {
            let old_sie = self.mstatus & MSTATUS_SIE;
            self.mstatus = (self.mstatus & !(MSTATUS_SIE | MSTATUS_SPIE | MSTATUS_SPP))
                | (old_sie << 4)
                | if from_mode == Mode::Supervisor {
                    MSTATUS_SPP
                } else {
                    0
                };
            self.sepc = pc & !0x3;
            self.scause = (1 << 63) | cause;
            self.stval = 0;
            let base = self.stvec & !0x3;
            let vector = if self.stvec & 0x3 == 1 {
                base.wrapping_add(cause * 4)
            } else {
                base
            };
            (Mode::Supervisor, vector)
        } else {
            let old_mie = self.mstatus & MSTATUS_MIE;
            self.mstatus = (self.mstatus & !(MSTATUS_MIE | MSTATUS_MPIE | MSTATUS_MPP))
                | (old_mie << 4)
                | ((from_mode as u64) << 11);
            self.mepc = pc & !0x3;
            self.mcause = (1 << 63) | cause;
            self.mtval = 0;
            let base = self.mtvec & !0x3;
            let vector = if self.mtvec & 0x3 == 1 {
                base.wrapping_add(cause * 4)
            } else {
                base
            };
            (Mode::Machine, vector)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CsrFile, Mode};

    #[test]
    fn csr_read_write_and_modify_return_old_value() {
        let mut csrs = CsrFile::default();
        assert_eq!(csrs.write(Mode::Machine, 0x340, 0x1234).unwrap(), 0);
        assert_eq!(csrs.set(Mode::Machine, 0x340, 0x10).unwrap(), 0x1234);
        assert_eq!(csrs.clear(Mode::Machine, 0x340, 0x04).unwrap(), 0x1234);
        assert_eq!(csrs.read(Mode::Machine, 0x340).unwrap(), 0x1230);
    }

    #[test]
    fn read_only_and_privilege_checks_reject_illegal_accesses() {
        let mut csrs = CsrFile::default();
        assert!(csrs.write(Mode::Machine, 0x301, 0).is_err());
        assert!(csrs.read(Mode::Supervisor, 0x300).is_err());
        assert!(csrs.read(Mode::Machine, 0x7c0).is_err());
    }

    #[test]
    fn misa_reports_the_implemented_atomic_extension() {
        let csrs = CsrFile::default();
        assert_ne!(csrs.read(Mode::Machine, 0x301).unwrap() & 1, 0);
    }

    #[test]
    fn time_csr_tracks_the_machine_cycle_counter() {
        let mut csrs = CsrFile::default();
        csrs.tick_cycle();
        csrs.tick_cycle();

        assert_eq!(csrs.read(Mode::Machine, 0xc01).unwrap(), 2);
    }

    #[test]
    fn delegated_interrupts_use_vectored_supervisor_trap_state() {
        let mut csrs = CsrFile::default();
        csrs.write(Mode::Machine, 0x303, 1 << 5).unwrap();
        csrs.write(Mode::Machine, 0x304, 1 << 5).unwrap();
        csrs.write(Mode::Machine, 0x105, 0x201).unwrap();
        csrs.write(Mode::Machine, 0x300, 1 << 1).unwrap();
        csrs.set_hardware_interrupts(1 << 5, 1 << 5);

        assert_eq!(csrs.pending_interrupt(Mode::Supervisor), Some(5));
        assert_eq!(
            csrs.take_interrupt(Mode::Supervisor, 0x4000, 5),
            (Mode::Supervisor, 0x214)
        );
        assert_eq!(csrs.read(Mode::Supervisor, 0x142).unwrap(), (1 << 63) | 5);
        assert_eq!(csrs.read(Mode::Supervisor, 0x141).unwrap(), 0x4000);
    }

    #[test]
    fn supervisor_status_is_a_masked_view_of_machine_status() {
        let mut csrs = CsrFile::default();
        csrs.write(Mode::Machine, 0x300, 1 << 3 | 1 << 8 | 1 << 7)
            .unwrap();
        assert_eq!(
            csrs.read(Mode::Supervisor, 0x100).unwrap() & (1 << 8),
            1 << 8
        );
        csrs.write(Mode::Supervisor, 0x100, 1 << 5).unwrap();
        assert_eq!(csrs.read(Mode::Machine, 0x300).unwrap() & (1 << 5), 1 << 5);
    }

    #[test]
    fn supervisor_interrupt_csrs_are_limited_to_delegated_bits() {
        let mut csrs = CsrFile::default();
        csrs.write(Mode::Machine, 0x303, 1 << 5 | 1 << 7).unwrap();
        csrs.write(Mode::Supervisor, 0x104, u64::MAX).unwrap();
        assert_eq!(csrs.read(Mode::Machine, 0x304).unwrap(), 1 << 5 | 1 << 7);
    }

    #[test]
    fn satp_ignores_unsupported_translation_modes() {
        let mut csrs = CsrFile::default();
        csrs.write(Mode::Supervisor, 0x180, 8 << 60 | 0x1234)
            .unwrap();
        assert_eq!(
            csrs.read(Mode::Supervisor, 0x180).unwrap(),
            8 << 60 | 0x1234
        );
        csrs.write(Mode::Supervisor, 0x180, 9 << 60 | 0x5678)
            .unwrap();
        assert_eq!(
            csrs.read(Mode::Supervisor, 0x180).unwrap(),
            8 << 60 | 0x1234
        );
    }

    #[test]
    fn delegated_exception_saves_supervisor_trap_state() {
        let mut csrs = CsrFile::default();
        csrs.write(Mode::Machine, 0x302, 1 << 9).unwrap();
        csrs.write(Mode::Machine, 0x305, 0x100).unwrap();
        csrs.write(Mode::Machine, 0x105, 0x200).unwrap();
        csrs.write(Mode::Machine, 0x300, 1 << 1).unwrap();

        assert_eq!(
            csrs.take_exception(Mode::Supervisor, 0x1234, 9, 0),
            (Mode::Supervisor, 0x200)
        );
        assert_eq!(csrs.read(Mode::Supervisor, 0x141).unwrap(), 0x1234);
        assert_eq!(csrs.read(Mode::Supervisor, 0x142).unwrap(), 9);
        let status = csrs.read(Mode::Machine, 0x300).unwrap();
        assert_eq!(status & (1 << 1), 0);
        assert_eq!(status & (1 << 5), 1 << 5);
        assert_eq!(status & (1 << 8), 1 << 8);
    }

    #[test]
    fn cycle_and_retired_counters_wrap_and_are_independent() {
        let mut csrs = CsrFile::default();
        csrs.write(Mode::Machine, 0xb00, u64::MAX).unwrap();
        csrs.write(Mode::Machine, 0xb02, 4).unwrap();

        csrs.tick_cycle();
        csrs.retire_instruction();

        assert_eq!(csrs.read(Mode::Machine, 0xb00).unwrap(), 0);
        assert_eq!(csrs.read(Mode::Machine, 0xb02).unwrap(), 5);
    }
}
