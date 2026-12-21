use thiserror::Error;

use crate::machine::{
    bus::{Alignment, Bus, Device},
    csr::CsrFile,
    flag::Field,
    mmu::pte::Pte,
    mode::Mode,
};
pub mod pte;

const OFFSET: Field = Field::new(12, 0);
const VPN0: Field = Field::new(9, 12);
const VPN1: Field = Field::new(9, 21);
const VPN2: Field = Field::new(9, 30);
const SATP_PPN: Field = Field::new(44, 0);

#[derive(Debug, Error)]
pub enum MmuError {
    #[error("InstructionPageFault {vaddr:x}")]
    Instruction { vaddr: u64 },
    #[allow(dead_code)]
    #[error("LoadPageFault {vaddr:x}")]
    Load { vaddr: u64 },
    #[allow(dead_code)]
    #[error("StorePageFault {vaddr:x}")]
    Store { vaddr: u64 },
}

pub enum Satp {
    Bare,
    Sv39 { ppn: u64 },
    Unsupported,
}

impl From<u64> for Satp {
    fn from(val: u64) -> Self {
        let mode = val >> 60;
        match mode {
            0 => Satp::Bare,
            8 => {
                let ppn = SATP_PPN.get_pure(val) << 12;
                Satp::Sv39 { ppn }
            }
            _ => Satp::Unsupported,
        }
    }
}

pub struct Vaddr {
    pub vpn: [u16; 3],
    pub offset: u16,
}

impl Vaddr {
    pub fn from_vaddr(vaddr: u64) -> Option<Self> {
        let shifted = (vaddr as i64) >> 38;
        if shifted != 0 && shifted != -1 {
            None
        } else {
            let vpn0 = VPN0.get_pure(vaddr) as u16;
            let vpn1 = VPN1.get_pure(vaddr) as u16;
            let vpn2 = VPN2.get_pure(vaddr) as u16;
            let offset = OFFSET.get_pure(vaddr) as u16;
            let va = Vaddr {
                vpn: [vpn0, vpn1, vpn2],
                offset,
            };
            Some(va)
        }
    }
}

#[derive(PartialEq, Eq, Debug, Clone, Copy)]
pub enum Access {
    LoadInstruction,
    Load,
    Store,
}

#[derive(Default)]
pub struct Mmu;

impl Mmu {
    pub fn translate(
        &self,
        access: Access,
        vaddr: u64,
        mode: Mode,
        bus: &Bus,
        csr: &CsrFile,
    ) -> Result<u64, MmuError> {
        let satp = csr.satp;
        let satp_parsed = Satp::from(satp);
        match satp_parsed {
            Satp::Bare => Ok(vaddr),
            Satp::Sv39 { ppn } => self.translate_sv39(access, vaddr, ppn, mode, bus, csr),
            Satp::Unsupported => Err(Self::get_err(access, vaddr)),
        }
    }

    pub fn translate_sv39(
        &self,
        access: Access,
        vaddr: u64,
        mut table_pa: u64,
        mode: Mode,
        bus: &Bus,
        csr: &CsrFile,
    ) -> Result<u64, MmuError> {
        let vaddr_s = match Vaddr::from_vaddr(vaddr) {
            Some(vaddr_s) => vaddr_s,
            None => return Err(Self::get_err(access, vaddr)),
        };
        for level in (0..=2).rev() {
            let vpn = vaddr_s.vpn[level] as u64;
            let pte_addr = table_pa
                .checked_add(vpn << 3)
                .ok_or_else(|| Self::get_err(access, vaddr))?;
            let raw_pte = bus
                .load_u64(pte_addr, Alignment::None)
                .map_err(|_| Self::get_err(access, vaddr))?;
            let pte = Pte::from(raw_pte);
            if !pte.valid || (!pte.read && pte.write) {
                return Err(Self::get_err(access, vaddr));
            }
            let is_leaf = pte.read || pte.write || pte.execute;
            if is_leaf {
                return Self::check_pte(access, vaddr, &vaddr_s, level, mode, &pte, csr);
            }
            if level == 0 || pte.accessed || pte.dirty || pte.user {
                return Err(Self::get_err(access, vaddr));
            }
            table_pa = pte.ppn << 12;
        }
        Err(Self::get_err(access, vaddr))
    }

    pub fn gen_addr(level: usize, pte: &Pte, vaddr_s: &Vaddr) -> u64 {
        let offset = vaddr_s.offset as u64;
        let vpn0 = vaddr_s.vpn[0] as u64;
        let vpn1 = vaddr_s.vpn[1] as u64;
        let ppn0 = pte.ppns[0] as u64;
        let ppn1 = pte.ppns[1] as u64;
        let ppn2 = pte.ppns[2] as u64;

        match level {
            2 => (ppn2 << 30) | (vpn1 << 21) | (vpn0 << 12) | offset,
            1 => (ppn2 << 30) | (ppn1 << 21) | (vpn0 << 12) | offset,
            0 => (ppn2 << 30) | (ppn1 << 21) | (ppn0 << 12) | offset,
            _ => unreachable!("all levels covered"),
        }
    }

    pub fn check_pte(
        access: Access,
        vaddr: u64,
        vaddr_s: &Vaddr,
        level: usize,
        mode: Mode,
        pte: &Pte,
        csr: &CsrFile,
    ) -> Result<u64, MmuError> {
        let access_ok = match access {
            Access::LoadInstruction => pte.execute,
            Access::Load => pte.read || pte.execute && csr.mstatus.get_mxr(),
            Access::Store => pte.write,
        };
        if !access_ok {
            return Err(Self::get_err(access, vaddr));
        }
        let mode_ok = match mode {
            Mode::User => pte.user,
            Mode::Supervisor => {
                !pte.user
                    || (access == Access::Load || access == Access::Store) && csr.mstatus.get_sum()
            }
            Mode::Machine => true,
        };
        if !mode_ok {
            return Err(Self::get_err(access, vaddr));
        }
        let level_ok = match level {
            2 => pte.ppns[1] == 0 && pte.ppns[0] == 0,
            1 => pte.ppns[0] == 0,
            0 => true,
            _ => unreachable!("all levels covered"),
        };
        if !level_ok {
            return Err(Self::get_err(access, vaddr));
        }
        Ok(Self::gen_addr(level, pte, vaddr_s))
    }

    pub fn get_err(access: Access, vaddr: u64) -> MmuError {
        match access {
            Access::LoadInstruction => MmuError::Instruction { vaddr },
            Access::Load => MmuError::Load { vaddr },
            Access::Store => MmuError::Store { vaddr },
        }
    }
}
