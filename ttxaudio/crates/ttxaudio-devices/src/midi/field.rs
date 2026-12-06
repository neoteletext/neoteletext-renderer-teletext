//! One setting of a family's table of settings ([`PatchField`]): the name
//! a person sets it by, and the values it takes.

/// One setting of a family: its name, and the least and the greatest
/// value it takes. A field that is an enumeration there reads as
/// the ordinal of its value, from 0, and names its values in order; a
/// boolean is the enumeration `false`, `true`. A field's number is its
/// place in its family's table, from 0, and is never reused or reordered.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PatchField {
    /// The field's name.
    pub name: &'static str,
    /// The least value it reads.
    pub least: i32,
    /// The greatest value it reads.
    pub greatest: i32,
    /// An enumeration's values in order, the first reading as 0; empty for
    /// a number.
    pub values: &'static [&'static str],
}

impl PatchField {
    /// A number from `least` to `greatest`.
    #[must_use]
    pub const fn range(name: &'static str, least: i32, greatest: i32) -> Self {
        Self { name, least, greatest, values: &[] }
    }

    /// An enumeration of `values`, read as 0 to one less than their count.
    #[must_use]
    pub const fn choice(name: &'static str, values: &'static [&'static str]) -> Self {
        let mut greatest: i32 = 0;
        let mut counted: usize = 1;
        while counted < values.len() {
            greatest = greatest.saturating_add(1);
            counted = counted.saturating_add(1);
        }
        Self { name, least: 0, greatest, values }
    }

    /// `value` held to the field's range: what a read function answers for
    /// a stored byte beyond it.
    #[must_use]
    pub const fn hold(&self, value: i32) -> i32 {
        if value < self.least {
            self.least
        } else if value > self.greatest {
            self.greatest
        } else {
            value
        }
    }
}

/// Why a setting cannot be given a value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SettingError {
    /// The family has no setting of that number.
    NoSuchSetting,
    /// The value is outside the setting's range.
    OutOfRange,
}

impl PatchField {
    /// `value` if it is in the field's range.
    ///
    /// # Errors
    /// [`SettingError::OutOfRange`] for a value below [`PatchField::least`]
    /// or above [`PatchField::greatest`].
    pub const fn check(&self, value: i32) -> Result<i32, SettingError> {
        if value < self.least || value > self.greatest { Err(SettingError::OutOfRange) } else { Ok(value) }
    }
}
