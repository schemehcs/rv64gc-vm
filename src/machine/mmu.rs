use super::{memory::Memory, mode::Mode};

const SATP_MODE_SV39: u64 = 8;
const SATP_PPN_MASK: u64 = (1 << 44) - 1;
const PTE_PPN_MASK: u64 = (1 << 44) - 1;
const PTE_VALID: u64 = 1 << 0;
const PTE_READ: u64 = 1 << 1;
const PTE_WRITE: u64 = 1 << 2;
const PTE_EXECUTE: u64 = 1 << 3;
const PTE_USER: u64 = 1 << 4;
const PTE_ACCESSED: u64 = 1 << 6;
const PTE_DIRTY: u64 = 1 << 7;
const MSTATUS_MPRV: u64 = 1 << 17;
const MSTATUS_SUM: u64 = 1 << 18;
const MSTATUS_MXR: u64 = 1 << 19;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessType {
    Instruction,
    Load,
    Store,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TranslationFault {
    Access,
    Page,
}

impl TranslationFault {
    pub fn cause(self, access: AccessType) -> u64 {
        match (self, access) {
            (Self::Access, AccessType::Instruction) => 1,
            (Self::Access, AccessType::Load) => 5,
            (Self::Access, AccessType::Store) => 7,
            (Self::Page, AccessType::Instruction) => 12,
            (Self::Page, AccessType::Load) => 13,
            (Self::Page, AccessType::Store) => 15,
        }
    }
}

pub fn translate(
    memory: &mut Memory,
    mode: Mode,
    satp: u64,
    mstatus: u64,
    virtual_address: u64,
    access: AccessType,
) -> Result<usize, TranslationFault> {
    let effective_mode = if mode == Mode::Machine
        && access != AccessType::Instruction
        && mstatus & MSTATUS_MPRV != 0
    {
        Mode::try_from((mstatus >> 11) & 0x3).unwrap_or(Mode::Machine)
    } else {
        mode
    };

    let translation_mode = satp >> 60;
    if effective_mode == Mode::Machine || translation_mode == 0 {
        return usize::try_from(virtual_address).map_err(|_| TranslationFault::Access);
    }
    if translation_mode != SATP_MODE_SV39 {
        return Err(TranslationFault::Page);
    }

    let sign = (virtual_address >> 38) & 1;
    let upper = virtual_address >> 39;
    if (sign == 0 && upper != 0) || (sign == 1 && upper != (1 << 25) - 1) {
        return Err(TranslationFault::Page);
    }

    let mut table = (satp & SATP_PPN_MASK) << 12;
    for level in (0..=2).rev() {
        let vpn = (virtual_address >> (12 + level * 9)) & 0x1ff;
        let pte_address = table.checked_add(vpn * 8).ok_or(TranslationFault::Access)?;
        let pte_address = usize::try_from(pte_address).map_err(|_| TranslationFault::Access)?;
        let pte = memory
            .load_u64(pte_address)
            .map_err(|_| TranslationFault::Access)?;

        if pte & PTE_VALID == 0 || pte & PTE_WRITE != 0 && pte & PTE_READ == 0 {
            return Err(TranslationFault::Page);
        }
        if pte & (PTE_READ | PTE_EXECUTE) == 0 {
            if level == 0 || pte & (PTE_USER | PTE_ACCESSED | PTE_DIRTY) != 0 {
                return Err(TranslationFault::Page);
            }
            table = ((pte >> 10) & PTE_PPN_MASK) << 12;
            continue;
        }

        let user_page = pte & PTE_USER != 0;
        match effective_mode {
            Mode::User if !user_page => return Err(TranslationFault::Page),
            Mode::Supervisor
                if user_page
                    && (access == AccessType::Instruction || mstatus & MSTATUS_SUM == 0) =>
            {
                return Err(TranslationFault::Page);
            }
            _ => {}
        }
        let permitted = match access {
            AccessType::Instruction => pte & PTE_EXECUTE != 0,
            AccessType::Load => {
                pte & PTE_READ != 0 || mstatus & MSTATUS_MXR != 0 && pte & PTE_EXECUTE != 0
            }
            AccessType::Store => pte & PTE_WRITE != 0,
        };
        if !permitted {
            return Err(TranslationFault::Page);
        }

        let ppn = (pte >> 10) & PTE_PPN_MASK;
        let lower_ppn_bits = level * 9;
        let lower_ppn_mask = (1 << lower_ppn_bits) - 1;
        if ppn & lower_ppn_mask != 0 {
            return Err(TranslationFault::Page);
        }

        let mut updated_pte = pte | PTE_ACCESSED;
        if access == AccessType::Store {
            updated_pte |= PTE_DIRTY;
        }
        if updated_pte != pte {
            memory
                .store_slice(pte_address, &updated_pte.to_le_bytes())
                .map_err(|_| TranslationFault::Access)?;
        }

        let translated_ppn = (ppn & !lower_ppn_mask) | ((virtual_address >> 12) & lower_ppn_mask);
        let physical_address = (translated_ppn << 12) | (virtual_address & 0xfff);
        return usize::try_from(physical_address).map_err(|_| TranslationFault::Access);
    }

    Err(TranslationFault::Page)
}

#[cfg(test)]
mod tests {
    use super::{AccessType, TranslationFault, translate};
    use crate::machine::{memory::Memory, mode::Mode};

    const SATP_SV39: u64 = 8 << 60;
    const PTE_FLAGS: u64 = 0b1111;

    fn map_page(memory: &mut Memory, virtual_address: u64, physical_address: u64, flags: u64) {
        let root = 0x1000;
        let level1 = 0x2000;
        let level0 = 0x3000;
        let vpn2 = (virtual_address >> 30) & 0x1ff;
        let vpn1 = (virtual_address >> 21) & 0x1ff;
        let vpn0 = (virtual_address >> 12) & 0x1ff;
        for (table, index, next) in [(root, vpn2, level1), (level1, vpn1, level0)] {
            let pte = ((next >> 12) << 10) | 1;
            memory
                .store_slice((table + index * 8) as usize, &pte.to_le_bytes())
                .unwrap();
        }
        let leaf = ((physical_address >> 12) << 10) | flags | 1;
        memory
            .store_slice((level0 + vpn0 * 8) as usize, &leaf.to_le_bytes())
            .unwrap();
    }

    #[test]
    fn translates_sv39_and_sets_accessed_and_dirty_bits() {
        let mut memory = Memory::new(0x10_000);
        map_page(&mut memory, 0x4000, 0x8000, PTE_FLAGS);
        let satp = SATP_SV39 | 1;

        assert_eq!(
            translate(
                &mut memory,
                Mode::Supervisor,
                satp,
                0,
                0x4123,
                AccessType::Load
            ),
            Ok(0x8123)
        );
        assert_eq!(
            translate(
                &mut memory,
                Mode::Supervisor,
                satp,
                0,
                0x4123,
                AccessType::Store
            ),
            Ok(0x8123)
        );

        let leaf_pte = memory.load_u64(0x3000 + 4 * 8).unwrap();
        assert_ne!(leaf_pte & (1 << 6), 0);
        assert_ne!(leaf_pte & (1 << 7), 0);
    }

    #[test]
    fn reports_permission_and_noncanonical_page_faults() {
        let mut memory = Memory::new(0x10_000);
        map_page(&mut memory, 0x4000, 0x8000, 0b1001);

        assert_eq!(
            translate(
                &mut memory,
                Mode::Supervisor,
                SATP_SV39 | 1,
                0,
                0x4000,
                AccessType::Load
            ),
            Err(TranslationFault::Page)
        );
        assert_eq!(
            translate(
                &mut memory,
                Mode::Supervisor,
                SATP_SV39 | 1,
                0,
                1 << 39,
                AccessType::Instruction
            ),
            Err(TranslationFault::Page)
        );
    }

    #[test]
    fn machine_mode_bypasses_sv39_translation() {
        let mut memory = Memory::new(0x10_000);
        assert_eq!(
            translate(
                &mut memory,
                Mode::Machine,
                SATP_SV39 | 1,
                0,
                0x1234,
                AccessType::Load
            ),
            Ok(0x1234)
        );
    }
}
