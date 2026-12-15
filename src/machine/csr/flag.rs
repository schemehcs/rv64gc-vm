/// (mask, offset)
pub type Field = (u64, u8);

pub trait Flag {
    fn get(&self) -> u64;
    fn set(&mut self, val: u64);

    fn copy_field(&mut self, to: Field, from: Field) {
        let val = self.get_field(from);
        self.set_field(to, val);
    }

    fn get_field(&self, field: Field) -> u64 {
        let val = self.get();
        (val & field.0) >> field.1
    }

    fn set_field(&mut self, field: Field, field_val: u64) {
        let old_val = self.get();
        let new_val = (old_val & !field.0) | ((field_val << field.1) & field.0);
        self.set(new_val);
    }

    fn clear_field(&mut self, field: Field) {
        self.set_field(field, 0);
    }
}
