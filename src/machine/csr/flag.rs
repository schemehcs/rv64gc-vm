/// (mask, offset)
#[derive(Debug, Clone, Copy)]
pub struct Field {
    pub mask: u64,
    pub offset: u8,
}

impl Field {
    pub const fn from_raw(mask: u64) -> Self {
        Field { mask, offset: 0 }
    }

    pub const fn new(width: u64, offset: u8) -> Self {
        let mask: u64 = ((1 << width) - 1) << offset;
        Field { mask, offset }
    }

    pub const fn get(&self, dest: u64) -> u64 {
        self.mask & dest
    }

    pub const fn set(&self, dest: u64, val: u64) -> u64 {
        let src_bits = (val << self.offset) & self.mask;
        (dest & !self.mask) | src_bits
    }

    pub const fn clear(&self, dest: u64) -> u64 {
        self.set(dest, 0)
    }

    pub const fn check(&self, dest: u64, val: u64) -> bool {
        let src_bits = (val << self.offset) & self.mask;
        self.get(dest) == src_bits
    }

    pub const fn accrue(&self, dest: u64, val: u64) -> u64 {
        let old_val = self.get(dest);
        let new_val = old_val | val << self.offset;
        self.set(dest, new_val)
    }

    pub const fn combine(lst: &[Field]) -> Field {
        let mut mask = 0u64;
        let len = lst.len();
        let mut i = 0;
        while i < len {
            let elt = lst[i];
            mask |= elt.mask;
            i += 1;
        }
        Field::from_raw(mask)
    }
}

pub trait Flag {
    fn get(&self) -> u64;
    fn set(&mut self, val: u64);

    fn copy_field(&mut self, to: Field, from: Field) {
        let val = self.get_field(from);
        self.set_field(to, val);
    }

    fn get_field(&self, field: Field) -> u64 {
        field.get(self.get()) >> field.offset
    }

    fn set_field(&mut self, field: Field, val: u64) {
        self.set(field.set(self.get(), val));
    }

    fn check_field(&self, field: Field, val: u64) -> bool {
        field.check(self.get(), val)
    }

    fn clear_field(&mut self, field: Field) {
        self.set(field.clear(self.get()));
    }

    fn accrue_field(&mut self, field: Field, val: u64) {
        self.set(field.accrue(self.get(), val));
    }
}
