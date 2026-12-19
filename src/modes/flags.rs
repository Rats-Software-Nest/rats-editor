//! Conjunto compacto de valores enumerados, usado por capacidades e regiões.

use std::{fmt, marker::PhantomData};

/// Enumeração finita que pode compor um [`FlagSet`].
pub trait Flag: Copy + 'static {
    /// Todos os valores, na ordem de declaração.
    const ALL: &'static [Self];
    /// Posição do valor em [`Flag::ALL`], menor que 32.
    fn index(self) -> u32;
}

/// Conjunto de valores de uma enumeração [`Flag`].
pub struct FlagSet<T> {
    bits: u32,
    marker: PhantomData<T>,
}

impl<T: Flag> FlagSet<T> {
    pub fn empty() -> Self {
        Self::from_bits(0)
    }

    pub fn of(values: &[T]) -> Self {
        values
            .iter()
            .fold(Self::empty(), |set, &value| set.with(value))
    }

    pub fn all() -> Self {
        Self::of(T::ALL)
    }

    pub fn with(self, value: T) -> Self {
        Self::from_bits(self.bits | Self::bit(value))
    }

    pub fn without(self, value: T) -> Self {
        Self::from_bits(self.bits & !Self::bit(value))
    }

    pub fn contains(self, value: T) -> bool {
        self.bits & Self::bit(value) != 0
    }

    pub fn union(self, other: Self) -> Self {
        Self::from_bits(self.bits | other.bits)
    }

    /// Valores de `self` ausentes em `other`.
    pub fn difference(self, other: Self) -> Self {
        Self::from_bits(self.bits & !other.bits)
    }

    pub fn is_empty(self) -> bool {
        self.bits == 0
    }

    pub fn len(self) -> usize {
        self.bits.count_ones() as usize
    }

    /// Valores do conjunto, na ordem de declaração.
    pub fn iter(self) -> impl Iterator<Item = T> {
        T::ALL
            .iter()
            .copied()
            .filter(move |&value| self.contains(value))
    }

    fn bit(value: T) -> u32 {
        1 << value.index()
    }

    fn from_bits(bits: u32) -> Self {
        Self {
            bits,
            marker: PhantomData,
        }
    }
}

impl<T> Clone for FlagSet<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for FlagSet<T> {}

impl<T> PartialEq for FlagSet<T> {
    fn eq(&self, other: &Self) -> bool {
        self.bits == other.bits
    }
}

impl<T> Eq for FlagSet<T> {}

impl<T: Flag> Default for FlagSet<T> {
    fn default() -> Self {
        Self::empty()
    }
}

impl<T: Flag + fmt::Debug> fmt::Debug for FlagSet<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

impl<T: Flag> FromIterator<T> for FlagSet<T> {
    fn from_iter<I: IntoIterator<Item = T>>(values: I) -> Self {
        values
            .into_iter()
            .fold(Self::empty(), |set, value| set.with(value))
    }
}
