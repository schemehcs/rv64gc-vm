use crate::machine::flag::{Field, Flag};
const MEIE: Field = Field::new(1, 11);
const MTIE: Field = Field::new(1, 7);
const MSIE: Field = Field::new(1, 3);
const SEIE: Field = Field::new(1, 9);
const STIE: Field = Field::new(1, 5);
const SSIE: Field = Field::new(1, 1);
const SIE: Field = Field::combine(&[SEIE, STIE, SSIE]);
const MIE: Field = Field::combine(&[MEIE, MTIE, MSIE, SIE]);

#[derive(Default)]
pub struct Mie(u64);

impl Flag for Mie {
    fn get(&self) -> u64 {
        self.0
    }

    fn set(&mut self, val: u64) {
        self.0 = val;
    }
}

impl Mie {
    pub fn get_mie(&self) -> u64 {
        self.get_field(MIE)
    }

    pub fn set_mie(&mut self, val: u64) {
        self.set_field(MIE, val);
    }

    pub fn get_sie(&self) -> u64 {
        self.get_field(SIE)
    }

    pub fn set_sie(&mut self, val: u64) {
        self.set_field(SIE, val);
    }
}
