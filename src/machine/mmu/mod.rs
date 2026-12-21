use thiserror::Error;

use crate::machine::{
    bus::{Alignment, Bus, Device},
    csr::CsrFile,
    flag::Field,
    mmu::pte::Pte,
    mode::Mode,
};
pub mod pte;

const SATP_PPN: Field = Field::new(44, 0);
const PTE_ACCESSED: u64 = 1 << 6;
const PTE_DIRTY: u64 = 1 << 7;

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
    Sv48 { ppn: u64 },
    Sv57 { ppn: u64 },
    Unsupported,
}

impl From<u64> for Satp {
    fn from(val: u64) -> Self {
        let mode = val >> 60;
        match mode {
            0 => Satp::Bare,
            8..=10 => {
                let ppn = SATP_PPN.get_pure(val) << 12;
                match mode {
                    8 => Satp::Sv39 { ppn },
                    9 => Satp::Sv48 { ppn },
                    10 => Satp::Sv57 { ppn },
                    _ => unreachable!(),
                }
            }
            _ => Satp::Unsupported,
        }
    }
}

pub struct Vaddr {
    pub vpn: [u16; 5],
}

impl Vaddr {
    pub fn from_vaddr(vaddr: u64, levels: usize) -> Option<Self> {
        if !(3..=5).contains(&levels) {
            return None;
        }
        let sign_bit = 12 + levels * 9 - 1;
        let shifted = (vaddr as i64) >> sign_bit;
        if shifted != 0 && shifted != -1 {
            return None;
        }
        let vpn = std::array::from_fn(|level| ((vaddr >> (12 + level * 9)) & 0x1ff) as u16);
        Some(Vaddr { vpn })
    }
}

#[derive(PartialEq, Eq, Debug, Clone, Copy)]
pub enum Access {
    LoadInstruction,
    Load,
    Store,
}

#[derive(Clone, Copy)]
pub struct Translation {
    pub address: u64,
    dirty_pte: Option<(u64, u64)>,
}

#[derive(Default)]
pub struct Mmu;

impl Mmu {
    pub fn translate(
        &self,
        access: Access,
        vaddr: u64,
        mode: Mode,
        bus: &mut Bus,
        csr: &CsrFile,
    ) -> Result<Translation, MmuError> {
        if mode == Mode::Machine {
            return Ok(Translation {
                address: vaddr,
                dirty_pte: None,
            });
        }
        let satp = csr.satp;
        let satp_parsed = Satp::from(satp);
        match satp_parsed {
            Satp::Bare => Ok(Translation {
                address: vaddr,
                dirty_pte: None,
            }),
            Satp::Sv39 { ppn } => self.translate_sv(access, vaddr, ppn, 3, mode, bus, csr),
            Satp::Sv48 { ppn } => self.translate_sv(access, vaddr, ppn, 4, mode, bus, csr),
            Satp::Sv57 { ppn } => self.translate_sv(access, vaddr, ppn, 5, mode, bus, csr),
            Satp::Unsupported => Err(Self::get_err(access, vaddr)),
        }
    }

    pub fn mark_store_committed(
        &self,
        bus: &mut Bus,
        translation: Translation,
    ) -> Result<(), MmuError> {
        let Some((pte_addr, vaddr)) = translation.dirty_pte else {
            return Ok(());
        };
        let raw_pte = bus
            .load_u64(pte_addr, Alignment::None)
            .map_err(|_| Self::get_err(Access::Store, vaddr))?;
        if raw_pte & PTE_DIRTY == 0 {
            bus.store_u64(pte_addr, raw_pte | PTE_DIRTY, Alignment::None)
                .map_err(|_| Self::get_err(Access::Store, vaddr))?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn translate_sv(
        &self,
        access: Access,
        vaddr: u64,
        mut table_pa: u64,
        levels: usize,
        mode: Mode,
        bus: &mut Bus,
        csr: &CsrFile,
    ) -> Result<Translation, MmuError> {
        let vaddr_s = match Vaddr::from_vaddr(vaddr, levels) {
            Some(vaddr_s) => vaddr_s,
            None => return Err(Self::get_err(access, vaddr)),
        };
        for level in (0..levels).rev() {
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
                let address = Self::check_pte(access, vaddr, level, mode, &pte, csr)?;
                let needs_ad_update = !pte.accessed || access == Access::Store && !pte.dirty;
                if needs_ad_update && !csr.adue_enabled() {
                    return Err(Self::get_err(access, vaddr));
                }
                let updated_pte = raw_pte | PTE_ACCESSED;
                if updated_pte != raw_pte {
                    bus.store_u64(pte_addr, updated_pte, Alignment::None)
                        .map_err(|_| Self::get_err(access, vaddr))?;
                }
                return Ok(Translation {
                    address,
                    dirty_pte: (access == Access::Store).then_some((pte_addr, vaddr)),
                });
            }
            if level == 0 || pte.accessed || pte.dirty || pte.user {
                return Err(Self::get_err(access, vaddr));
            }
            table_pa = pte.ppn << 12;
        }
        Err(Self::get_err(access, vaddr))
    }

    fn gen_addr(level: usize, pte: &Pte, vaddr: u64) -> u64 {
        let page_offset_bits = 12 + level * 9;
        let offset_mask = (1_u64 << page_offset_bits) - 1;
        (pte.ppn << 12) | (vaddr & offset_mask)
    }

    pub fn check_pte(
        access: Access,
        vaddr: u64,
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
        let ppn_alignment_mask = (1_u64 << (level * 9)) - 1;
        let level_ok = pte.ppn & ppn_alignment_mask == 0;
        if !level_ok {
            return Err(Self::get_err(access, vaddr));
        }
        Ok(Self::gen_addr(level, pte, vaddr))
    }

    pub fn get_err(access: Access, vaddr: u64) -> MmuError {
        match access {
            Access::LoadInstruction => MmuError::Instruction { vaddr },
            Access::Load => MmuError::Load { vaddr },
            Access::Store => MmuError::Store { vaddr },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Access, Mmu, MmuError, Satp, Vaddr};
    use crate::machine::{
        bus::{Alignment, Bus, Device},
        csr::CsrFile,
        mode::Mode,
    };

    #[test]
    fn walks_sv39_sv48_and_sv57_page_tables() {
        for (satp_mode, levels, vaddr) in [
            (8, 3, 0x0000_0000_8123_4abc),
            (9, 4, 0x0000_1234_5678_9abc),
            (10, 5, 0x0012_3456_789a_bcde),
        ] {
            let mut bus = Bus::default();
            let root = 0x8000_0000;
            let physical_page = 0x8123_4000;
            let va = Vaddr::from_vaddr(vaddr, levels).unwrap();
            let mut table = root;

            for level in (1..levels).rev() {
                let next_table = root + ((levels - level) as u64) * 0x1000;
                let pte = ((next_table >> 12) << 10) | 1;
                bus.store_u64(table + va.vpn[level] as u64 * 8, pte, Alignment::None)
                    .unwrap();
                table = next_table;
            }

            let leaf = ((physical_page >> 12) << 10) | 0x4b;
            bus.store_u64(table + va.vpn[0] as u64 * 8, leaf, Alignment::None)
                .unwrap();

            let mut csr = CsrFile::default();
            csr.satp = ((satp_mode as u64) << 60) | (root >> 12);
            let translated = Mmu::default()
                .translate(
                    Access::LoadInstruction,
                    vaddr,
                    Mode::Supervisor,
                    &mut bus,
                    &csr,
                )
                .unwrap();
            assert_eq!(translated.address, physical_page | (vaddr & 0xfff));
        }
    }

    #[test]
    fn sv57_rejects_noncanonical_addresses() {
        assert!(Vaddr::from_vaddr(1 << 56, 5).is_none());
    }

    #[test]
    fn satp_modes_identify_supported_page_table_depths() {
        assert!(matches!(Satp::from(8 << 60), Satp::Sv39 { .. }));
        assert!(matches!(Satp::from(9 << 60), Satp::Sv48 { .. }));
        assert!(matches!(Satp::from(10 << 60), Satp::Sv57 { .. }));
    }

    #[test]
    fn machine_mode_bypasses_satp_translation() {
        let mut csr = CsrFile::default();
        csr.satp = 10 << 60;
        let address = 0x8020_1048;
        let translation = Mmu::default()
            .translate(
                Access::LoadInstruction,
                address,
                Mode::Machine,
                &mut Bus::default(),
                &csr,
            )
            .unwrap();
        assert_eq!(translation.address, address);
    }

    #[test]
    fn sets_accessed_and_dirty_bits_on_leaf_accesses() {
        let mut bus = Bus::default();
        let root = 0x8000_0000;
        let middle = root + 0x1000;
        let leaf_table = root + 0x2000;
        let virtual_address = 0x0000_0000_8123_4abc;
        let physical_page = 0x8123_4000;
        let va = Vaddr::from_vaddr(virtual_address, 3).unwrap();
        let root_pte_addr = root + va.vpn[2] as u64 * 8;
        let middle_pte_addr = middle + va.vpn[1] as u64 * 8;
        let leaf_pte_addr = leaf_table + va.vpn[0] as u64 * 8;

        bus.store_u64(root_pte_addr, ((middle >> 12) << 10) | 1, Alignment::None)
            .unwrap();
        bus.store_u64(
            middle_pte_addr,
            ((leaf_table >> 12) << 10) | 1,
            Alignment::None,
        )
        .unwrap();
        let initial_leaf_pte = ((physical_page >> 12) << 10) | 0x0f;
        bus.store_u64(leaf_pte_addr, initial_leaf_pte, Alignment::None)
            .unwrap();

        let mut csr = CsrFile::default();
        csr.satp = (8 << 60) | (root >> 12);
        let mmu = Mmu::default();

        assert!(csr.adue_enabled());
        csr.write(Mode::Machine, 0x30a, 0).unwrap();
        assert!(!csr.adue_enabled());
        assert!(matches!(
            mmu.translate(
                Access::LoadInstruction,
                virtual_address,
                Mode::Supervisor,
                &mut bus,
                &csr,
            ),
            Err(MmuError::Instruction { .. })
        ));
        assert_eq!(
            bus.load_u64(leaf_pte_addr, Alignment::None).unwrap(),
            initial_leaf_pte
        );
        csr.write(Mode::Machine, 0x30a, 1 << 61).unwrap();
        assert!(csr.adue_enabled());

        let translation = mmu
            .translate(
                Access::LoadInstruction,
                virtual_address,
                Mode::Supervisor,
                &mut bus,
                &csr,
            )
            .unwrap();
        assert_eq!(
            translation.address,
            physical_page | (virtual_address & 0xfff)
        );
        assert_eq!(
            bus.load_u64(leaf_pte_addr, Alignment::None).unwrap(),
            initial_leaf_pte | (1 << 6)
        );

        let store_translation = mmu
            .translate(
                Access::Store,
                virtual_address,
                Mode::Supervisor,
                &mut bus,
                &csr,
            )
            .unwrap();
        assert_eq!(
            bus.load_u64(leaf_pte_addr, Alignment::None).unwrap(),
            initial_leaf_pte | (1 << 6)
        );
        mmu.mark_store_committed(&mut bus, store_translation)
            .unwrap();
        assert_eq!(
            bus.load_u64(leaf_pte_addr, Alignment::None).unwrap(),
            initial_leaf_pte | (1 << 6) | (1 << 7)
        );
    }
}
